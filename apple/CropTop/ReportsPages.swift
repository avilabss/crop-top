import SwiftUI

/// Whether a crash report may be sent, the choice for later ones, and a problem in somebody's own words.
struct ReportsPages: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        let words = model.words
        if let reports = model.reports, let state = model.questions, let page = state.page {
            NavigationStack {
                // Each page is a new one, with nothing of the last one typed into it.
                Group {
                    switch page {
                    case .settings: SettingsPage(reports: reports, state: state)
                    case .crash(let report): CrashPage(reports: reports, state: state, report: report)
                    case .problem(let text): ProblemPage(reports: reports, text: text)
                    case .checkProblem(let report): CheckPage(reports: reports, report: report)
                    case .sent(let number, let mail, let toCopy):
                        SentPage(reports: reports, number: number, mail: mail, toCopy: toCopy)
                    case .tooLate:
                        Page(title: words.tooLate) {
                            Text(words.tooLateText)
                        } buttons: {
                            CloseButton(title: words.done, reports: reports)
                        }
                    }
                }
                .id(page)
            }
            // Words that somebody typed aren't lost by a slip of the finger.
            .interactiveDismissDisabled(page.hasWords)
            #if os(macOS)
            // A line with a report's number fits, which is the longest that every report has.
            .frame(width: 560, height: 480)
            #endif
        }
    }
}

private extension ReportsPage {
    var hasWords: Bool {
        switch self {
        case .problem, .checkProblem: true
        default: false
        }
    }
}

/// The title and the buttons belong to the whole form: on a section of it, SwiftUI would add them for each of its parts.
private struct Page<Content: View, Buttons: ToolbarContent>: View {
    let title: String
    @ViewBuilder let content: Content
    @ToolbarContentBuilder let buttons: Buttons
    @EnvironmentObject private var model: AppModel

    var body: some View {
        let words = model.words
        Form {
            if let reports = model.reports, model.questions?.notSaved == true {
                Section {
                    Warning(text: "\(words.notKept). \(words.notKeptText)")
                    Button(words.ok, action: reports.dismissNotSaved)
                }
            }
            content
        }
        .formStyle(.grouped)
        .navigationTitle(title)
        .toolbar { buttons }
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        #endif
    }
}

private struct CloseButton: ToolbarContent {
    let title: String
    let reports: Reports

    var body: some ToolbarContent {
        ToolbarItem(placement: .cancellationAction) { Button(title, action: reports.closePage) }
    }
}

private struct SettingsPage: View {
    let reports: Reports
    let state: ReportsState
    @EnvironmentObject private var model: AppModel

    var body: some View {
        let words = model.words
        Page(title: words.settings) {
            Section {
                // The choice shown may be one that couldn't be read, so choosing it again has to count: a button does, a picker
                // doesn't.
                ForEach([(Reporting.ask, words.ask), (.always, words.always), (.never, words.never)], id: \.1) { reporting, name in
                    Button {
                        reports.setReporting(reporting: reporting)
                    } label: {
                        HStack {
                            Text(name).foregroundStyle(Color.primary)
                            Spacer()
                            if state.reporting == reporting { Image(systemName: "checkmark").fontWeight(.semibold) }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.borderless)
                    .accessibilityAddTraits(state.reporting == reporting ? .isSelected : [])
                }
            } header: {
                Text(words.afterACrash)
            } footer: {
                Text(words.reportTextApple)
            }
            Section {
                Button(words.reportAProblem, action: reports.reportProblem)
            }
        } buttons: {
            CloseButton(title: words.done, reports: reports)
        }
    }
}

private struct CrashPage: View {
    let reports: Reports
    let state: ReportsState
    let report: String
    @EnvironmentObject private var model: AppModel
    @State private var note = ""
    @State private var always = false

    var body: some View {
        let words = model.words
        Page(title: words.crashTitle) {
            Section { Text(words.crashText) }
            Section {
                TextField(words.note, text: $note)
                if reports.isTooLong(note: note) { Warning(text: words.tooLong) }
                if state.reporting == .always { Text(words.whyAsked) } else { Toggle(words.alwaysFromNowOn, isOn: $always) }
            } footer: {
                Text(words.noteText)
            }
            Section(words.wholeReport) { ToTheLetter(text: report) }
        } buttons: {
            CloseButton(title: words.dontSend, reports: reports)
            ToolbarItem(placement: .confirmationAction) {
                // Without the key that others like it have: Return pressed once too often would send it unseen.
                Button(words.send) { reports.sendCrash(note: note, always: always) }.keyboardShortcut(nil)
            }
        }
    }
}

private struct ProblemPage: View {
    let reports: Reports
    @State var text: String
    @EnvironmentObject private var model: AppModel
    /// About five lines, to say that more than one is welcome.
    @ScaledMetric private var height = 120.0

    var body: some View {
        let words = model.words
        Page(title: words.problemQuestion) {
            Section {
                // An editor within a form gets as high as all its text on iOS 27, whatever its frame says. One that lies over a place
                // of a fixed height doesn't.
                Color.clear.frame(height: height).overlay { TextEditor(text: $text).accessibilityLabel(words.problemQuestion) }
                if reports.isTooLong(note: text) { Warning(text: words.tooLong) }
            } footer: {
                Text(words.problemText)
            }
        } buttons: {
            CloseButton(title: words.back, reports: reports)
            ToolbarItem(placement: .confirmationAction) {
                Button(words.next) { reports.checkProblem(text: text) }.disabled(text.allSatisfy(\.isWhitespace))
            }
        }
    }
}

private struct CheckPage: View {
    let reports: Reports
    let report: String
    @EnvironmentObject private var model: AppModel
    @State private var isReady = false

    var body: some View {
        let words = model.words
        Page(title: words.checkTitle) {
            Section(words.wholeReport) { ToTheLetter(text: report) }
        } buttons: {
            CloseButton(title: words.back, reports: reports)
            ToolbarItem(placement: .confirmationAction) {
                Button(words.send, action: reports.sendProblem).keyboardShortcut(nil).disabled(!isReady)
            }
        }
        .task {
            // It stands where "Next" was, so the second press of a double-click would send the report unseen.
            try? await Task.sleep(for: .seconds(0.5))
            isReady = true
        }
    }
}

private struct SentPage: View {
    let reports: Reports
    let number: String
    let mail: String
    let toCopy: String
    @EnvironmentObject private var model: AppModel
    @Environment(\.openURL) private var openURL
    @State private var hasNoMail = false
    @State private var isCopied = false

    var body: some View {
        let words = model.words
        Page(title: words.thanks) {
            Section {
                Text(words.thanksText)
                ToTheLetter(text: number)
            }
            Section {
                Button(words.write) { openURL(URL(string: mail)!) { hasNoMail = !$0 } }
                if hasNoMail { Warning(text: words.noMail) }
                Button(isCopied ? words.copied : words.copy) {
                    Clipboard.copy(toCopy)
                    isCopied = true
                }
            }
        } buttons: {
            CloseButton(title: words.done, reports: reports)
        }
    }
}

/// What is sent, or a report's number. iPhones and iPads add a hyphen where they break a word of a language, so this is in none.
private struct ToTheLetter: View {
    let text: String

    var body: some View {
        Text(exact)
            .font(.system(.caption, design: .monospaced))
            .textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var exact: AttributedString {
        var exact = AttributedString(text)
        exact.languageIdentifier = "zxx" // ISO 639's "no linguistic content"
        return exact
    }
}
