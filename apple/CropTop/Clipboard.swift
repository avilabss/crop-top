import SwiftUI
import UniformTypeIdentifiers

#if os(iOS)
/// iPhones and iPads ask whether the app may paste, unless it was the system's own button. So look at the kinds first, which
/// doesn't count.
@MainActor
enum Clipboard {
    private static var board: UIPasteboard { .general }

    static func pictures(otherName: String) -> [Chosen] {
        board.hasImages ? board.itemProviders.pictures.map { ChosenLater($0, otherName: otherName) } : []
    }
    static var text: String? { board.hasStrings || board.hasURLs ? board.string ?? board.url?.absoluteString : nil }

    static func copy(_ text: String) { board.string = text }
    static func copy(_ file: URL) { board.itemProviders = NSItemProvider(contentsOf: file).map { [$0] } ?? [] }
}
#else
@MainActor
enum Clipboard {
    private static var board: NSPasteboard { .general }

    static func pictures(otherName: String) -> [Chosen] {
        let onlyPictures: [NSPasteboard.ReadingOptionKey: Any] = [
            .urlReadingFileURLsOnly: true, .urlReadingContentsConformToTypes: [UTType.image.identifier],
        ]
        if let files = board.readObjects(forClasses: [NSURL.self], options: onlyPictures) as? [URL], !files.isEmpty {
            return files.map { ChosenFile($0) }
        }
        guard let kind = board.types?.first(where: { UTType($0.rawValue)?.conforms(to: .image) == true }), let data = board.data(forType: kind)
        else { return [] }
        return [ChosenLater(NSItemProvider(item: data as NSData, typeIdentifier: kind.rawValue), otherName: otherName)]
    }

    static var text: String? { board.string(forType: .string) }

    static func copy(_ text: String) {
        board.clearContents()
        board.setString(text, forType: .string)
    }

    /// The file itself for the Finder or a mail, and the picture for a text or a drawing.
    static func copy(_ file: URL) {
        board.clearContents()
        board.writeObjects([file as NSURL])
        if let kind = UTType(filenameExtension: file.pathExtension), let data = try? Data(contentsOf: file) {
            board.setData(data, forType: NSPasteboard.PasteboardType(kind.identifier))
        }
    }
}
#endif

extension [NSItemProvider] {
    var pictures: [NSItemProvider] { filter { $0.hasItemConformingToTypeIdentifier(UTType.image.identifier) } }
}

/// Tells who can't see it.
@MainActor
func announce(_ text: String) {
    #if os(iOS)
    UIAccessibility.post(notification: .announcement, argument: text)
    #else
    guard let window = NSApplication.shared.mainWindow else { return }
    NSAccessibility.post(
        element: window, notification: .announcementRequested,
        userInfo: [.announcement: text, .priority: NSAccessibilityPriorityLevel.medium.rawValue])
    #endif
}
