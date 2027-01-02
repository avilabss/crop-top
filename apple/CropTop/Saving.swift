import Photos
import SwiftUI

#if os(iOS)
extension AppModel {
    /// From the keyboard. The button asks where to.
    func save(_ result: Outcome) { saveToFiles([result]) }
    func saveAll() { saveToFiles(state.results.filter(\.isDone)) }

    /// The file as it is, to the byte, which the simpler ways of adding a picture don't promise.
    func saveToPhotos(_ results: [Outcome]) {
        Task {
            guard await PHPhotoLibrary.requestAuthorization(for: .addOnly) == .authorized else {
                notices.notice = Notice(text: words.noPhotosAccess, isProblem: true)
                return
            }
            let files = results.compactMap(file)
            // All of them or none, or "Saved" would be true for a part only.
            guard files.count == results.count else { return told(NotSaved.Outdated) }
            do {
                try await PHPhotoLibrary.shared().performChanges {
                    for file in files { PHAssetCreationRequest.forAsset().addResource(with: .photo, fileURL: file, options: nil) }
                }
                tellSaved(files.count)
            } catch {
                told(error)
            }
        }
    }

    /// Into a folder, beside what is there. The system's dialog for a single file would write it by itself, and also over the
    /// original.
    func saveToFiles(_ results: [Outcome]) {
        let dialog = UIDocumentPickerViewController(forOpeningContentTypes: [.folder])
        dialog.delegate = FolderChosen.shared
        FolderChosen.shared.save = { [weak self] in self?.save(results.map(\.id), in: $0) }
        UIApplication.shared.front?.present(dialog, animated: true)
    }

    private func save(_ results: [UInt32], in folder: URL) {
        Task { [core] in
            // For when somebody leaves the app in the middle of a file. If it takes longer than iOS allows, which is about 30 seconds,
            // the app has to stop where it is until they come back, or iOS would end it.
            var work = UIBackgroundTaskIdentifier.invalid
            let rest: @MainActor @Sendable () -> Void = {
                UIApplication.shared.endBackgroundTask(work)
                work = .invalid
            }
            work = UIApplication.shared.beginBackgroundTask(expirationHandler: rest)
            do {
                try await Task.detached {
                    try write(to: folder) { folder in
                        // One may be saved while others are still being made.
                        if results.count == 1 {
                            try core.saveBeside(id: results[0], folder: folder)
                        } else {
                            try core.saveAll(ids: results, folder: folder)
                        }
                    }
                }.value
                tellSaved(results.count)
            } catch {
                told(error)
            }
            rest()
        }
    }
}

/// With the system's leave, and its word to others that use the folder, such as iCloud.
private func write(to folder: URL, _ write: (String) throws -> Void) throws {
    let isAllowed = folder.startAccessingSecurityScopedResource()
    defer { if isAllowed { folder.stopAccessingSecurityScopedResource() } }
    var refused: NSError?
    var saved: Result<Void, Error>?
    NSFileCoordinator().coordinate(writingItemAt: folder, options: .forMerging, error: &refused) { folder in
        saved = Result { try write(folder.path(percentEncoded: false)) }
    }
    if let refused { throw refused }
    try saved?.get()
}

private final class FolderChosen: NSObject, UIDocumentPickerDelegate {
    /// The dialog doesn't keep it.
    static let shared = FolderChosen()
    var save: (URL) -> Void = { _ in }

    func documentPicker(_: UIDocumentPickerViewController, didPickDocumentsAt folders: [URL]) { folders.first.map(save) }
}

extension UIApplication {
    /// What everything else lies below.
    var front: UIViewController? {
        let windows = connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }
        var front = windows.first?.rootViewController
        while let next = front?.presentedViewController { front = next }
        return front
    }
}
#else
extension AppModel {
    func save(_ result: Outcome) {
        let dialog = NSSavePanel()
        dialog.nameFieldStringValue = result.name
        dialog.canCreateDirectories = true
        ask(dialog, 1) { [core] place in
            // Before the core looks at it, so that a file which comes after that is another one.
            let before = identity(of: place)
            do {
                try core.save(id: result.id, to: place.path(percentEncoded: false))
            } catch NotSaved.OnlyTheSystemCan {
                guard let file = core.handOut(id: result.id) else { throw NotSaved.Outdated }
                try replace(place, ifStill: before, with: URL(filePath: file)) {
                    try core.save(id: result.id, to: place.path(percentEncoded: false))
                }
            }
        }
    }

    func saveAll() {
        // Those that can be seen now. While somebody chooses a folder, others can come.
        let results = state.results.filter(\.isDone).map(\.id)
        let dialog = NSOpenPanel()
        dialog.canChooseDirectories = true
        dialog.canChooseFiles = false
        dialog.canCreateDirectories = true
        dialog.prompt = words.save
        ask(dialog, results.count) { [core] in try core.saveAll(ids: results, folder: $0.path(percentEncoded: false)) }
    }

    private func ask(_ dialog: NSSavePanel, _ count: Int, _ write: @escaping @Sendable (URL) throws -> Void) {
        guard let window = NSApplication.shared.mainWindow else { return }
        dialog.beginSheetModal(for: window) { [weak self] answer in
            guard answer == .OK, let place = dialog.url, let self else { return }
            self.saveBegins()
            Task {
                do {
                    try await Task.detached { try write(place) }.value
                    self.tellSaved(count, at: [place])
                    self.saveEnded(well: true)
                } catch {
                    self.told(error)
                    self.saveEnded(well: false)
                }
            }
        }
    }
}
#endif

extension AppModel {
    fileprivate func tellSaved(_ count: Int, at files: [URL] = []) {
        let text = count == 1 ? words.saved : words.savedAll.replacingOccurrences(of: "{count}", with: "\(count)")
        notices.notice = Notice(text: text, isSaved: true, files: files)
        frame.changed(to: core.nod())
        #if os(iOS)
        UINotificationFeedbackGenerator().notificationOccurred(.success)
        #endif
    }
}

/// Hands a finished file to another app, by the system's own sheet. A lazy `ShareLink` would leave "Copy" out of it, and one that
/// isn't lazy would keep the file of every result there ever was.
struct ShareButton: View {
    let title: String
    let file: () -> URL?
    @StateObject private var anchor = Anchor()

    var body: some View {
        Button {
            if let file = file() { anchor.share(file) }
        } label: {
            Label(title, systemImage: "square.and.arrow.up").labelStyle(.iconOnly)
        }
        .background(AnchorView(anchor: anchor))
    }
}

/// Where the sheet's arrow points to.
@MainActor
private final class Anchor: ObservableObject {
    #if os(iOS)
    let view = UIView()

    func share(_ file: URL) {
        let sheet = UIActivityViewController(activityItems: [file], applicationActivities: nil)
        sheet.popoverPresentationController?.sourceView = view
        UIApplication.shared.front?.present(sheet, animated: true)
    }
    #else
    let view = NSView()

    func share(_ file: URL) {
        NSSharingServicePicker(items: [file]).show(relativeTo: view.bounds, of: view, preferredEdge: .minY)
    }
    #endif
}

#if os(iOS)
private struct AnchorView: UIViewRepresentable {
    let anchor: Anchor
    func makeUIView(context: Context) -> UIView { anchor.view }
    func updateUIView(_: UIView, context: Context) {}
}
#else
private struct AnchorView: NSViewRepresentable {
    let anchor: Anchor
    func makeNSView(context: Context) -> NSView { anchor.view }
    func updateNSView(_: NSView, context: Context) {}
}

/// In one step, so that a full disk leaves what was there. The sandbox allows nothing beside a file that somebody chose, but the
/// system has a folder on the same disk for this.
///
/// Copying takes its time, and another program may put another file there meanwhile, even an original. So `ask` goes to the core
/// once more, right before the step itself.
private func replace(_ place: URL, ifStill before: NSObject?, with file: URL, asking ask: () throws -> Void) throws {
    let files = FileManager.default
    let folder = try files.url(for: .itemReplacementDirectory, in: .userDomainMask, appropriateFor: place, create: true)
    defer { try? files.removeItem(at: folder) }
    let copy = folder.appending(path: place.lastPathComponent)
    try files.copyItem(at: file, to: copy)
    do {
        return try ask() // It's gone by now, so the core could save it.
    } catch NotSaved.OnlyTheSystemCan {
        guard let now = identity(of: place), now == before else { throw NotSaved.Outdated }
    }
    _ = try files.replaceItemAt(place, withItemAt: copy)
}

/// The system's number for the file that is there now, if there is one.
private func identity(of place: URL) -> NSObject? {
    // A URL of its own each time, as one remembers what it was told.
    let place = URL(filePath: place.path(percentEncoded: false))
    return try? place.resourceValues(forKeys: [.fileResourceIdentifierKey]).fileResourceIdentifier as? NSObject
}
#endif
