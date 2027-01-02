import SwiftUI

@main
struct CropTopApp: App {
    @StateObject private var model = AppModel.shared
    @Environment(\.scenePhase) private var phase
    #if os(macOS)
    @NSApplicationDelegateAdaptor private var delegate: AppDelegate
    #endif

    var body: some Scene {
        #if os(macOS)
        // One, as only one large photo is in memory at a time. The app ends with it.
        Window(appName, id: "main") {
            Workbench().environmentObject(model).frame(minWidth: 380, minHeight: 460)
        }
        .defaultSize(width: 1040, height: 720)
        .commands { Commands(model: model) }
        #else
        WindowGroup {
            Workbench().environmentObject(model)
        }
        .onChange(of: phase) { phase in
            switch phase {
            case .active: model.reports?.cameToFront()
            case .background: model.core.rest()
            default: break
            }
        }
        .commands { Commands(model: model) }
        #endif
    }
}

/// From identity.xcconfig, by way of Info.plist.
let appName = fact("CFBundleDisplayName")

private func fact(_ key: String) -> String { Bundle.main.object(forInfoDictionaryKey: key) as? String ?? "" }

/// Pages about the app.
enum Links {
    static let site = URL(string: "https://" + fact("AppSite"))!
    static let source = URL(string: "https://" + fact("AppSource"))!
    static let licences = Bundle.main.url(forResource: "licences", withExtension: "txt")!
    static let version = fact("CFBundleShortVersionString")
}

/// The menus of a Mac, and of an iPad with a keyboard.
private struct Commands: SwiftUI.Commands {
    @ObservedObject var model: AppModel

    var body: some SwiftUI.Commands {
        let words = model.words
        CommandGroup(replacing: .appSettings) {
            Button(words.settings + "…") { model.reports?.openSettings() }.keyboardShortcut(",")
        }
        CommandGroup(replacing: .newItem) {
            Button(words.open + "…") { model.isChoosingFiles = true }.keyboardShortcut("o")
        }
        CommandGroup(replacing: .saveItem) {
            Button(words.save + "…") { model.save() }.keyboardShortcut("s").disabled(!model.canSave)
        }
        CommandGroup(after: .pasteboard) {
            Divider()
            Button(words.copyLink, action: model.copyLink)
            Button(words.pasteLink, action: model.pasteLink)
        }
        CommandMenu(words.crop) {
            Button(words.turn, action: model.turn).keyboardShortcut("r").disabled(model.state.stage != .one)
        }
        #if os(macOS)
        CommandGroup(replacing: .appInfo) {
            Button(words.about) {
                let credits = NSAttributedString(
                    string: "\(words.`private`)\n\n\(words.credit)",
                    attributes: [.font: NSFont.systemFont(ofSize: NSFont.smallSystemFontSize), .foregroundColor: NSColor.secondaryLabelColor])
                NSApplication.shared.orderFrontStandardAboutPanel(options: [.credits: credits])
            }
        }
        CommandGroup(replacing: .help) {
            Link(words.source, destination: Links.source)
            Button(words.licences) { NSWorkspace.shared.open(Links.licences) }
        }
        #endif
    }
}

#if os(macOS)
@MainActor
private final class AppDelegate: NSObject, NSApplicationDelegate {
    /// All that were opened together, which SwiftUI would tell of one by one.
    func application(_: NSApplication, open files: [URL]) { AppModel.shared.open(files) }

    /// A file that is being written gets finished first.
    func applicationShouldTerminate(_ app: NSApplication) -> NSApplication.TerminateReply {
        AppModel.shared.canEnd(answer: app.reply) ? .terminateNow : .terminateLater
    }

    func applicationWillTerminate(_: Notification) { AppModel.shared.reports?.finish() }
}
#endif
