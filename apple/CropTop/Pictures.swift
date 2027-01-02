import Accelerate
import ImageIO
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// How to find a chosen picture again after the system ended the app.
enum KeptPicture: Codable {
    /// Of a file elsewhere, with the right to open it.
    case bookmark(Data)
    /// Of a copy, by its place within their folder.
    case copy(String)

    var picture: ChosenFile? {
        switch self {
        case .bookmark(let data):
            var isOld = false
            return (try? URL(resolvingBookmarkData: data, bookmarkDataIsStale: &isOld)).map { ChosenFile($0) }
        case .copy(let place):
            let copy = ChosenFile.copies.appending(path: place)
            return FileManager.default.fileExists(atPath: copy.path(percentEncoded: false)) ? ChosenFile(copy, isCopy: true) : nil
        }
    }
}

protocol Keepable {
    var kept: KeptPicture? { get }
}

/// Somebody's own file where it lies, or a copy that another app handed over, which goes away with this.
final class ChosenFile: Chosen, Keepable {
    /// Only for the copies. Each has a folder of its own, so it can keep its name.
    static let copies = URL.temporaryDirectory.appending(path: "chosen", directoryHint: .isDirectory)

    private let file: URL
    private let isCopy: Bool
    /// The system lends access to it for as long as this is there, and wants it back.
    private let isLent: Bool

    init(_ file: URL, isCopy: Bool = false) {
        self.file = file
        self.isCopy = isCopy
        isLent = !isCopy && file.startAccessingSecurityScopedResource()
    }

    /// For a file that is gone once the call that hands it over ends.
    init(copying file: URL) throws {
        let own = Self.copies.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: own, withIntermediateDirectories: true)
        self.file = own.appending(path: file.lastPathComponent)
        (isCopy, isLent) = (true, false)
        try FileManager.default.copyItem(at: file, to: self.file)
    }

    deinit {
        if isLent { file.stopAccessingSecurityScopedResource() }
        if isCopy { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
    }

    /// Deletes the copies from earlier starts that nothing needs any more.
    static func clean(except used: Set<String>) {
        for own in (try? FileManager.default.contentsOfDirectory(at: copies, includingPropertiesForKeys: nil)) ?? []
        where !used.contains(own.lastPathComponent) {
            try? FileManager.default.removeItem(at: own)
        }
    }

    var kept: KeptPicture? {
        if isCopy { return .copy("\(file.deletingLastPathComponent().lastPathComponent)/\(file.lastPathComponent)") }
        return (try? file.bookmarkData()).map(KeptPicture.bookmark)
    }

    func name() -> String { file.lastPathComponent }
    func path() -> String? { file.path(percentEncoded: false) }
    func read(most _: UInt64) -> Data? { nil }
    func decode(most: UInt64) -> Pixels? { pixels(of: file, most: most) }
}

/// A picture that the photo library or another app hands over. It may have to come from the cloud first.
final class ChosenLater: Chosen, Keepable, @unchecked Sendable {
    /// For one that couldn't be had, or has no name.
    private let otherName: String
    private let isUnnamed: Bool
    private let answer = Answer()
    private let lock = NSLock()
    private var state: Loading

    private enum Loading {
        case notYet(ask: @Sendable () -> Void)
        case asked
        /// Nothing if it couldn't be had, for example without a connection.
        case done(ChosenFile?)
    }

    /// Asked for only when its turn comes, as somebody can choose hundreds.
    init(_ photo: PhotosPickerItem, otherName: String) {
        self.otherName = otherName
        isUnnamed = false
        state = .notYet { [answer] in Task { answer.give(try? await photo.loadTransferable(type: Photo.self)?.file) } }
    }

    /// Asked for at once: what is dropped can only be had while the drop is being taken.
    init(_ provider: NSItemProvider, otherName: String) {
        // Apple lets it be asked on any thread, without saying so to the compiler.
        nonisolated(unsafe) let provider = provider
        let kind = UTType.image.identifier
        self.otherName = otherName
        isUnnamed = provider.suggestedName == nil && !provider.hasRepresentationConforming(toTypeIdentifier: kind, fileOptions: .openInPlace)
        state = .asked
        // In place, the core knows where the original lies and leaves it alone. The Finder and Files offer that.
        _ = provider.loadInPlaceFileRepresentation(forTypeIdentifier: kind) { [answer] file, isInPlace, _ in
            answer.give(file.flatMap { isInPlace ? ChosenFile($0) : try? ChosenFile(copying: $0) })
        }
    }

    var kept: KeptPicture? {
        // Not while one is on its way from the cloud, for which nobody waits here.
        guard lock.try() else { return nil }
        defer { lock.unlock() }
        // It may be here already, though its turn hasn't come yet.
        if case .asked = state, let answer = answer.wait(until: .now()) { state = .done(answer.file) }
        return if case .done(let file) = state { file?.kept } else { nil }
    }

    func name() -> String { isUnnamed ? otherName : file()?.name() ?? otherName }
    func path() -> String? { file()?.path() }
    func read(most _: UInt64) -> Data? { nil }
    func decode(most: UInt64) -> Pixels? { file()?.decode(most: most) }

    /// Waits for it the first time, which the core's thread may. Never again, also not after it failed: the core asks for the name
    /// then, while the screen waits for it.
    private func file() -> ChosenFile? {
        lock.withLock {
            if case .done(let file) = state { return file }
            if case .notYet(let ask) = state { ask() }
            let file = answer.wait(until: .distantFuture)?.file
            state = .done(file)
            return file
        }
    }

    private final class Answer: @unchecked Sendable {
        private let isThere = DispatchSemaphore(value: 0)
        /// Written before the signal, and read after it.
        private(set) var file: ChosenFile?

        func give(_ file: ChosenFile?) {
            self.file = file
            isThere.signal()
        }

        /// Itself once the file is there, or nothing if that takes longer. Only once: after that it's in `state`.
        func wait(until time: DispatchTime) -> Answer? { isThere.wait(timeout: time) == .success ? self : nil }
    }

    private struct Photo: Transferable {
        let file: ChosenFile

        static var transferRepresentation: some TransferRepresentation {
            FileRepresentation(importedContentType: .image) { Photo(file: try ChosenFile(copying: $0.file)) }
        }
    }
}

/// With the system's decoder, for HEIC, camera files and whatever else it knows and the core doesn't.
private func pixels(of file: URL, most: UInt64) -> Pixels? {
    // The core calls from a thread of its own, where nothing else frees what Apple's frameworks leave behind.
    autoreleasepool {
        // Otherwise the system keeps every opened photo in memory.
        let once = [kCGImageSourceShouldCache: false] as CFDictionary
        guard let source = CGImageSourceCreateWithURL(file as CFURL, once),
            let facts = CGImageSourceCopyPropertiesAtIndex(source, CGImageSourceGetPrimaryImageIndex(source), once) as? [CFString: Any],
            let width = facts[kCGImagePropertyPixelWidth] as? Double, let height = facts[kCGImagePropertyPixelHeight] as? Double
        else { return nil }
        // A "thumbnail" of full size is the only kind that the system turns upright by itself.
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: Int(max(width, height) * min(1, (Double(most) / (width * height)).squareRoot())),
            kCGImageSourceShouldCache: false,
        ]
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, CGImageSourceGetPrimaryImageIndex(source), options as CFDictionary)
        else { return nil }
        let pixels = Pixels(width: UInt32(image.width), height: UInt32(image.height))
        let place = UnsafeMutableRawPointer(bitPattern: UInt(pixels.address()))
        guard let context = CGContext(
            data: place, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: image.width * 4,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else { return nil }
        context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        let isOpaque = [.none, .noneSkipFirst, .noneSkipLast].contains(image.alphaInfo)
        if !isOpaque {
            // Core Graphics can't draw into anything else than colours multiplied by their alpha, which the core doesn't want.
            var all = vImage_Buffer(
                data: place, height: vImagePixelCount(image.height), width: vImagePixelCount(image.width), rowBytes: image.width * 4)
            vImageUnpremultiplyData_RGBA8888(&all, &all, vImage_Flags(kvImageNoFlags))
        }
        return pixels
    }
}

extension CGImage {
    /// A picture from the core, without copying it.
    static func of(_ pixels: Pixels) -> CGImage? {
        let (width, height) = (Int(pixels.width()), Int(pixels.height()))
        let kept = Unmanaged.passRetained(pixels)
        guard let place = UnsafeRawPointer(bitPattern: UInt(pixels.address())),
            let provider = CGDataProvider(
                dataInfo: kept.toOpaque(), data: place, size: width * height * 4,
                releaseData: { kept, _, _ in Unmanaged<Pixels>.fromOpaque(kept!).release() })
        else {
            kept.release()
            return nil
        }
        return CGImage(
            width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.last.rawValue),
            provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
    }
}
