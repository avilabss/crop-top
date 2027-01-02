import SwiftUI

/// The core and what it shows, as SwiftUI wants it.
@MainActor
final class AppModel: ObservableObject {
    /// The one there is, also for the app's delegate, which files can reach before there is a window.
    static let shared = AppModel()

    let core: CropTop
    let words: Words
    /// The shapes and formats there are.
    let offer = everythingOffered
    let frame = FrameModel()
    @Published private(set) var state: CropTopState
    /// Not there for up to 3 seconds after two crashes in a row, as reports that wait then go out first.
    private(set) var reports: Reports?
    @Published private(set) var questions: ReportsState?
    @Published var isChoosingFiles = false
    #if os(iOS)
    @Published var isChoosingPhotos = false
    @Published var isAbout = false
    #endif
    /// The system's sheets and those of the app lie over the start screen. On a Mac they leave most of it to be seen.
    var isCovered: Bool {
        #if os(iOS)
        isChoosingFiles || isChoosingPhotos || isAbout || questions?.page != nil
        #else
        false
        #endif
    }
    let notices = Notices()
    #if os(macOS)
    /// Files that are being written.
    private var saving = 0
    /// Told whether the app can end, once it's asked to while a file is being written.
    private var mayEnd: ((Bool) -> Void)?

    /// Whether it can end now. Otherwise `answer` is called later: with a no if a file couldn't be saved, or nobody would hear of it.
    func canEnd(answer: @escaping (Bool) -> Void) -> Bool {
        if saving > 0 { mayEnd = answer }
        return saving == 0
    }

    func saveBegins() { saving += 1 }

    func saveEnded(well: Bool) {
        saving -= 1
        guard let mayEnd, saving == 0 || !well else { return }
        self.mayEnd = nil
        mayEnd(well)
    }
    #endif
    /// What was chosen last.
    private var pictures: [Chosen] = []
    #if os(iOS)
    /// What `keep` said, from when the screen is there. It waits until it's known whether there is a crash to ask about.
    private var toRestore: String?
    private var hasRestored = false
    #endif
    /// Pictures that wait for the answer about a crash, which one of them may have caused.
    private var waiting: [Chosen] = []
    /// Files that the system opens one by one, though they were chosen together.
    private var opened: [URL] = []

    private init() {
        let bell = Bell()
        #if os(macOS)
        ChosenFile.clean(except: [])
        #endif
        let results = URL.cachesDirectory.appending(path: "results", directoryHint: .isDirectory)
        core = CropTop(folder: results.path(percentEncoded: false), memory: memoryForPhoto(), listener: bell)
        words = core.words()
        state = core.state()
        bell.hear { [weak self] in self?.refresh() }
        startReports()
    }

    // What the core says

    /// Also right after each change made here, or a field would show its old text for a moment.
    private func refresh() {
        let new = core.state()
        guard new != state else { return }
        if new.stage != .one {
            frame.image = nil
        } else if frame.image == nil || new.preview != state.preview {
            frame.image = core.preview().flatMap(CGImage.of)
        }
        let isNews = new.isReady && !new.results.isEmpty && (!state.isReady || new.results != state.results)
        state = new
        frame.changed(to: core.frame())
        if isNews, let result = new.results.last {
            announce(([result.facts, result.meets ?? ""] + result.warnings).filter { !$0.isEmpty }.joined(separator: "\n"))
        }
    }

    func change(_ change: (CropTop) -> Void) {
        change(core)
        refresh()
    }

    func type(_ field: Field) -> Binding<String> {
        Binding { [self] in
            switch field {
            case .width: state.settings.width.text
            case .height: state.settings.height.text
            case .dpi: state.settings.dpi.text
            case .minSize: state.settings.min.text
            case .maxSize: state.settings.max.text
            }
        } set: { [self] text in
            change { $0.typeText(field: field, text: text) }
        }
    }

    func turn() { change { $0.turn() } }

    // Taking pictures

    func choose(_ pictures: [Chosen]) {
        guard !pictures.isEmpty else { return }
        guard questions?.asksFirst == false else {
            waiting = pictures
            return
        }
        self.pictures = pictures
        change { $0.choose(pictures: pictures) }
    }

    #if os(iOS)
    /// For when the system ends the app while nobody looks at it.
    func keep() -> String {
        let all = pictures.compactMap { ($0 as? Keepable)?.kept }
        let kept = Kept(core: core.keep(), pictures: all.count == pictures.count ? all : [])
        return (try? JSONEncoder().encode(kept)).map { String(decoding: $0, as: UTF8.self) } ?? ""
    }

    /// Goes on where `keep` was, unless something was opened meanwhile or a crash has to be asked about first. Only at the start:
    /// the system can take the screen away and bring it back while the app goes on.
    func restore(_ text: String) {
        guard toRestore == nil else { return }
        toRestore = text
        if questions != nil { restoreNow() }
    }

    private func restoreNow() {
        guard let text = toRestore, !hasRestored else { return }
        hasRestored = true
        var used: Set<String> = []
        if let kept = try? JSONDecoder().decode(Kept.self, from: Data(text.utf8)), pictures.isEmpty, waiting.isEmpty,
            questions?.asksFirst == false
        {
            let found = kept.pictures.compactMap(\.picture)
            pictures = found.count == kept.pictures.count ? found : []
            change { $0.chooseAgain(pictures: pictures, kept: kept.core) }
            for case .copy(let place) in kept.pictures { used.insert(String(place.prefix { $0 != "/" })) }
        }
        ChosenFile.clean(except: used)
    }

    private struct Kept: Codable {
        let core: String
        let pictures: [KeptPicture]
    }
    #endif

    func open(_ files: [URL]) { choose(files.map { ChosenFile($0) }) }

    /// All that come in the same moment belong together.
    func openWithOthers(_ file: URL) {
        opened.append(file)
        guard opened.count == 1 else { return }
        Task {
            open(opened)
            opened = []
        }
    }

    /// Dropped, or pasted with the system's own button.
    func take(_ providers: [NSItemProvider]) -> Bool {
        let pictures = providers.pictures.map { ChosenLater($0, otherName: words.pasted) }
        choose(pictures)
        return !pictures.isEmpty
    }

    /// Pictures, or a link with settings.
    func paste() {
        let pictures = Clipboard.pictures(otherName: words.pasted)
        if pictures.isEmpty { pasteLink() } else { choose(pictures) }
    }

    func pasteLink() {
        var isLink = false
        change { isLink = $0.openLink(link: Clipboard.text ?? "") }
        if !isLink { notices.notice = Notice(text: words.noLink) }
    }

    func copyLink() {
        Clipboard.copy(core.link())
        notices.notice = Notice(text: words.linkCopied)
    }

    // Giving results

    /// The one result there is, for the menu and the keyboard.
    var result: Outcome? { state.stage == .one && !state.outdated ? state.results.first { $0.isDone } : nil }

    /// Of several, once all are there.
    var canSaveAll: Bool { state.stage == .many && state.isReady && state.results.contains { $0.isDone } }

    var canSave: Bool { result != nil || canSaveAll }

    func save() {
        if let result { save(result) } else if canSaveAll { saveAll() }
    }

    func copy() {
        guard let result, let file = file(of: result) else { return }
        Clipboard.copy(file)
        notices.notice = Notice(text: words.pictureCopied)
    }

    /// Where a finished file lies, for another app.
    func file(of result: Outcome) -> URL? { core.handOut(id: result.id).map { URL(filePath: $0) } }

    func told(_ problem: Error) {
        notices.notice = Notice(text: (problem as? NotSaved).map(core.whyNotSaved) ?? words.notSaved, isProblem: true)
    }

    // Reports of crashes

    private func startReports() {
        let starting = Starting()
        let bell = Bell()
        bell.hear { [weak self] in self?.refreshQuestions() }
        // Beside this thread, because it reads and writes files. Not in a task, which would wait behind the busy main thread.
        DispatchQueue(label: "start", qos: .userInteractive).async { [weak self] in
            let reports = Reports(saySo: startSaySo(), listener: bell)
            starting.reports = reports
            starting.isDone.signal()
            Task { @MainActor in self?.begin(reports) }
        }
        // Mostly it takes milliseconds, and nobody notices 0.1 seconds.
        if starting.isDone.wait(timeout: .now() + 0.1) == .success { begin(starting.reports!) }

        let center = NotificationCenter.default
        // The system tells of a crash whenever it likes, mostly right after the start.
        center.addObserver(forName: .saySoCrash, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.reports?.lookForCrash() }
        }
        #if os(macOS)
        // The phases of a scene don't tell that somebody came back from another app.
        center.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.reports?.cameToFront() }
        }
        // Out of sight, the opened photo gives its memory back.
        center.addObserver(forName: NSApplication.didChangeOcclusionStateNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                if !NSApplication.shared.occlusionState.contains(.visible) { self?.core.rest() }
            }
        }
        #endif
    }

    /// Only the first call counts.
    private func begin(_ reports: Reports) {
        guard self.reports == nil else { return }
        self.reports = reports
        reports.cameToFront()
        refreshQuestions()
        reports.lookForCrash()
    }

    private func refreshQuestions() {
        guard let new = reports?.state(), new != questions else { return }
        questions = new
        #if os(iOS)
        // Before those that wait, whose copies it would take for old ones.
        restoreNow()
        #endif
        if !new.asksFirst {
            choose(waiting)
            waiting = []
        }
    }
}

/// Out here, as inside of the model its own `offer` hides the function.
private let everythingOffered = offer()

/// Something to say in a few words, which goes away by itself unless it is a problem.
struct Notice: Equatable {
    let text: String
    var isProblem = false
    var isSaved = false
    /// Saved files, to be shown where they lie.
    var files: [URL] = []
}

/// Apart from the rest of the state, so that only the notice is drawn anew when it comes and goes.
@MainActor
final class Notices: ObservableObject {
    @Published var notice: Notice?
}

/// Before anything else that could crash.
private func startSaySo() -> SaySo {
    let app = reportsApp()
    let own = URL.applicationSupportDirectory.appending(path: Bundle.main.bundleIdentifier!)
    var folder = own.appending(path: reportsFolder(), directoryHint: .isDirectory)
    // Not in the backup, as crashes wait in it for a yes, and a yes is one for this device. Apple takes it as a wish and promises
    // nothing. It fails only where Say So couldn't write either.
    try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try? folder.setResourceValues(values)
    return startSaySo(server: app.server, name: app.name, folder: folder)
}

/// A third of what the app may use, in bytes: the core counts on the rest for writing a result.
private func memoryForPhoto() -> UInt64 {
    #if os(iOS) && !targetEnvironment(simulator)
    // What iOS lets this app have, which is far less than the phone has.
    return UInt64(os_proc_available_memory()) / 3
    #else
    // Also in the simulator, where an app has the Mac's memory and iOS says that there is none: no picture would open.
    return ProcessInfo.processInfo.physicalMemory / 3
    #endif
}

/// What the main thread and the one that starts the reports tell each other.
private final class Starting: @unchecked Sendable {
    let isDone = DispatchSemaphore(value: 0)
    /// Written once, before the signal.
    var reports: Reports?
}

/// Rings on any thread, and is heard on the main one. Several rings before that are one.
private final class Bell: Listener {
    private let rings: AsyncStream<Void>
    private let bell: AsyncStream<Void>.Continuation

    init() { (rings, bell) = AsyncStream.makeStream(bufferingPolicy: .bufferingNewest(1)) }

    func changed() { bell.yield() }

    @MainActor
    func hear(_ act: @escaping @MainActor () -> Void) {
        Task { [rings] in for await _ in rings { act() } }
    }
}
