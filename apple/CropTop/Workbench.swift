import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// The picture and what to make of it: beside each other where there's room, or else below each other.
struct Workbench: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.colorScheme) private var scheme
    @State private var isOver = false
    #if os(iOS)
    @Environment(\.scenePhase) private var phase
    /// iOS brings it back after it ended the app by itself, and forgets it when somebody did.
    @SceneStorage("kept") private var kept = ""
    /// Whether it ended out of sight. After a crash in front of somebody, `kept` is from some earlier time, and what it brings back
    /// could crash the app each time it starts.
    @AppStorage("isAway") private var isAway = false
    @State private var photos: [PhotosPickerItem] = []
    #endif

    /// The narrowest at which a picture beside the settings is larger than one above them.
    private let wide: CGFloat = 640

    var body: some View {
        #if os(iOS)
        NavigationStack {
            content.navigationTitle(appName).navigationBarTitleDisplayMode(.inline).toolbar { Tools() }
                .onAppear {
                    model.restore(isAway ? kept : "")
                    isAway = false
                }
                .onChange(of: phase) { phase in
                    // Not in the background only: by then the system has put away what it brings back.
                    if phase == .inactive { kept = model.keep() } else { isAway = phase == .background }
                }
        }
        .tint(Color(cgColor: scheme.accent))
        #else
        content.toolbar { Tools() }.tint(Color(cgColor: scheme.accent))
        #endif
    }

    private var content: some View {
        GeometryReader { space in
            let isWide = space.size.width >= wide
            let layout = isWide ? AnyLayout(HStackLayout(spacing: 0)) : AnyLayout(VStackLayout(spacing: 0))
            layout {
                // Low is a phone held sideways, where the picture needs the room.
                Pictures(isOver: isOver, isLow: space.size.height < 420)
                    .overlay(alignment: .bottom) { NoticeView(words: model.words, notices: model.notices) }
                    .padding([.horizontal, .top], 16)
                    .padding(.bottom, isWide ? 16 : 8)
                    // So that the shapes and the bar with Save can be seen with it on the smallest phone, a field above a keyboard,
                    // and more than one of the choices on an iPad held upright.
                    .frame(height: isWide ? nil : max(150, min(space.size.height * 0.46, 520)))
                Choices()
                    // Wide enough on the smallest phone, held sideways, for a result's size on one line.
                    .frame(width: isWide ? min(360, space.size.width * 0.55) : nil)
            }
        }
        .onDrop(of: [.image], isTargeted: $isOver, perform: model.take)
        #if os(iOS)
        .onOpenURL(perform: model.openWithOthers)
        // As they are: otherwise iOS makes a JPEG of each HEIC first, and loses some of it.
        .photosPicker(isPresented: $model.isChoosingPhotos, selection: $photos, matching: .images, preferredItemEncoding: .current)
        .onChange(of: photos) { photos in
            model.choose(photos.map { ChosenLater($0, otherName: model.words.photos) })
            if !photos.isEmpty { self.photos = [] }
        }
        .sheet(isPresented: $model.isAbout) { About() }
        #endif
        .fileImporter(isPresented: $model.isChoosingFiles, allowedContentTypes: [.image], allowsMultipleSelection: true) {
            if case .success(let files) = $0 { model.open(files) }
        }
        .sheet(isPresented: Binding { model.questions?.page != nil } set: { if !$0 { model.reports?.closePage() } }) {
            ReportsPages()
        }
    }
}

/// Where to choose pictures, one in its frame, or the results of several.
private struct Pictures: View {
    let isOver: Bool
    let isLow: Bool
    @EnvironmentObject private var model: AppModel
    @Environment(\.dynamicTypeSize) private var letters

    var body: some View {
        VStack(spacing: 8) {
            ZStack {
                CropStage(
                    frame: model.frame, core: model.core, words: model.words, copy: model.copy, paste: model.paste, canCopy: model.result != nil
                )
                switch model.state.stage {
                case .empty, .opening: EmptyStage(isOver: isOver)
                case .one: EmptyView()
                case .many: Results(outcomes: model.state.results, isOutdated: model.state.outdated).background(.background)
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
            .overlay(alignment: .bottom) { Working(text: model.state.working).padding(12) }
            if model.state.stage == .one {
                FrameTools(frame: model.frame)
                if !isLow, !letters.isAccessibilitySize { Text(model.words.how).font(.caption).foregroundStyle(.secondary) }
            }
        }
    }
}

private struct Working: View {
    let text: String

    var body: some View {
        if !text.isEmpty {
            Text(text).font(.footnote).foregroundStyle(.white).padding(.horizontal, 14).padding(.vertical, 5)
                .background(Color(white: 0.1), in: Capsule())
        }
    }
}

private struct FrameTools: View {
    @ObservedObject var frame: FrameModel
    @EnvironmentObject private var model: AppModel
    @Environment(\.dynamicTypeSize) private var letters

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "plus.magnifyingglass").foregroundStyle(.secondary).accessibilityHidden(true)
            Slider(value: Binding { frame.zoom } set: { frame.changed(to: model.core.zoomTo(zoom: $0)) }, in: 1...model.offer.mostZoom) {
                Text(model.words.zoom)
            }
            .labelsHidden()
            Button(action: model.turn) {
                let label = Label(model.words.turn, systemImage: "rotate.right")
                if letters.isAccessibilitySize { label.labelStyle(.iconOnly) } else { label }
            }
            .buttonStyle(.bordered)
        }
    }
}

/// In the icon's colour, until there is a picture. Then everything around that is grey.
private struct EmptyStage: View {
    let isOver: Bool
    @EnvironmentObject private var model: AppModel
    @State private var isPointedAt = false
    @State private var inside = CGSize.zero

    var body: some View {
        ZStack {
            Color(cgColor: .ink)
            StartMarks(
                core: model.core, inside: inside, isHeld: isOver || isPointedAt, isCovered: model.isCovered, settings: model.state.settings,
                stage: model.state.stage
            )
            .accessibilityHidden(true)
            StartBlock(model: model).onGeometryChange(for: CGSize.self) { $0.size } action: { inside = $0 }
                .padding(40)
        }
        .onHover { isPointedAt = $0 }
    }
}

/// Doesn't watch the model, nor what the marks go by: iOS 16 closes an open menu when it's drawn anew.
private struct StartBlock: View {
    let model: AppModel
    @Environment(\.dynamicTypeSize) private var letters

    var body: some View {
        VStack(spacing: 12) {
            ChooseButton(model: model) {
                let label = Label(model.words.choosePictures, systemImage: "photo.on.rectangle")
                Group { if letters.isAccessibilitySize { label.labelStyle(.titleOnly) } else { label } }
                    .font(.headline).foregroundStyle(.black)
                    .padding(.horizontal, 20).padding(.vertical, 12)
                    .background(.white, in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            }
            #if os(iOS)
            // The system's own button, which may paste without being asked whether it may.
            PasteButton(supportedContentTypes: [.image]) { _ = model.take($0) }.tint(.black)
            #endif
            if hasRoomToDrop { Text(model.words.dropHere).font(.callout) }
            Text(model.words.`private`).font(.footnote).minimumScaleFactor(0.7)
        }
        // Nothing here can be scrolled, and larger letters would lose words on a small phone.
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .multilineTextAlignment(.center)
        .foregroundStyle(.white)
    }

    /// On a phone, two apps are never beside each other.
    private var hasRoomToDrop: Bool {
        #if os(iOS)
        UIDevice.current.userInterfaceIdiom == .pad
        #else
        true
        #endif
    }
}

/// On a Mac the system's dialog has everything. iPhones and iPads keep photos and files apart.
private struct ChooseButton<Content: View>: View {
    let model: AppModel
    @ViewBuilder let label: Content

    var body: some View {
        #if os(iOS)
        Menu {
            Button { model.isChoosingPhotos = true } label: { Label(model.words.photos, systemImage: "photo.on.rectangle") }
            Button { model.isChoosingFiles = true } label: { Label(model.words.files, systemImage: "folder") }
        } label: {
            label
        }
        #else
        Button { model.isChoosingFiles = true } label: { label }.buttonStyle(.plain)
        #endif
    }
}

private struct Tools: ToolbarContent {
    @EnvironmentObject private var model: AppModel

    var body: some ToolbarContent {
        #if os(iOS)
        ToolbarItem(placement: .navigationBarLeading) {
            if [.one, .many].contains(model.state.stage) {
                OtherPictures(model: model)
            }
        }
        ToolbarItem(placement: .navigationBarTrailing) {
            MoreMenu(model: model)
        }
        #else
        ToolbarItem {
            Button { model.isChoosingFiles = true } label: { Label(model.words.otherPictures, systemImage: "photo.on.rectangle") }
                .help(model.words.otherPictures)
        }
        #endif
    }
}

#if os(iOS)
// The toolbar's menus don't watch the model: iOS 16 closes an open menu when it's drawn anew, for example by a result that arrives.

private struct OtherPictures: View {
    let model: AppModel

    var body: some View {
        ChooseButton(model: model) { Label(model.words.otherPictures, systemImage: "photo.on.rectangle") }
    }
}

private struct MoreMenu: View {
    let model: AppModel

    var body: some View {
        let words = model.words
        Menu {
            Section {
                Button(action: model.copyLink) { Label(words.copyLink, systemImage: "link") }
                Button(action: model.pasteLink) { Label(words.pasteLink, systemImage: "doc.on.clipboard") }
            }
            Section {
                Button { model.reports?.openSettings() } label: { Label(words.settings, systemImage: "gearshape") }
                Button { model.isAbout = true } label: { Label(words.about, systemImage: "info.circle") }
            }
        } label: {
            Label(words.menu, systemImage: "ellipsis.circle")
        }
    }
}

private struct About: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss
    @State private var licences: URL?

    var body: some View {
        let words = model.words
        NavigationStack {
            List {
                Section {
                    LabeledContent(appName, value: Links.version)
                    Text(words.`private`)
                } footer: {
                    Text(words.credit)
                }
                Section {
                    Link(Links.site.host() ?? "", destination: Links.site)
                    Link(words.source, destination: Links.source)
                    Button(words.licences) { licences = Links.licences }
                }
            }
            .navigationTitle(words.about)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button(words.done) { dismiss() } } }
            .quickLookPreview($licences)
        }
    }
}
#endif

/// What was done, for a moment, or what went wrong, until somebody has read it.
private struct NoticeView: View {
    let words: Words
    @ObservedObject var notices: Notices

    var body: some View {
        Group {
            if let notice = notices.notice, !notice.isProblem {
                HStack(spacing: 12) {
                    if notice.isSaved { Image(systemName: "checkmark").fontWeight(.semibold).accessibilityHidden(true) }
                    Text(notice.text).font(.callout)
                    #if os(macOS)
                    if !notice.files.isEmpty { Button(words.showFile) { NSWorkspace.shared.activateFileViewerSelecting(notice.files) } }
                    #endif
                }
                .padding(.horizontal, 16).padding(.vertical, 10)
                .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
                .shadow(radius: 8, y: 2)
                .padding(16)
                .transition(.opacity)
                .task(id: notice) {
                    announce(notice.text)
                    // Long enough to read the longest of them.
                    try? await Task.sleep(for: .seconds(5))
                    if !Task.isCancelled { notices.notice = nil }
                }
            }
        }
        .animation(.default, value: notices.notice)
        .alert(
            notices.notice?.text ?? "", isPresented: Binding { notices.notice?.isProblem == true } set: { if !$0 { notices.notice = nil } }
        ) {
            // Not `.cancel`: on the Mac that would listen to Escape and leave Return without an effect.
            Button(words.ok) {}
        }
    }
}
