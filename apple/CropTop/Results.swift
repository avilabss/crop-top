import QuickLook
import SwiftUI

/// Of several pictures, each with its own file.
struct Results: View {
    let outcomes: [Outcome]
    let isOutdated: Bool

    var body: some View {
        ScrollView {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 290), spacing: 24, alignment: .top)], spacing: 16) {
                ForEach(outcomes, id: \.id) { outcome in
                    VStack(alignment: .leading, spacing: 6) {
                        if outcome.isDone { Finished(outcome: outcome, isOneOfMany: true, isOutdated: isOutdated) }
                        ForEach(outcome.warnings, id: \.self) { Warning(text: $0) }
                        Notes(outcome: outcome)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(.vertical, 4)
            // The last one can be pushed above the words about the work.
            .padding(.bottom, 44)
        }
    }
}

/// What it's good to know.
struct Notes: View {
    let outcome: Outcome

    var body: some View {
        ForEach(outcome.notes, id: \.self) {
            Text($0).font(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// The one result, or the way to save all, always below the settings.
struct ResultBar: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dynamicTypeSize) private var letters

    var body: some View {
        let state = model.state
        let isLarge = letters.isAccessibilitySize
        if state.stage == .many || state.results.contains(where: { $0.isDone || !isLarge && !$0.warnings.isEmpty }) {
            VStack(alignment: .leading, spacing: 6) {
                if state.stage == .many {
                    SaveButton(title: model.words.saveAll, isMain: true, outcomes: state.results.filter(\.isDone))
                        .frame(maxWidth: .infinity).disabled(!model.canSaveAll)
                } else if isLarge {
                    ForEach(state.results.filter(\.isDone), id: \.id) { Takers(outcome: $0, isOneOfMany: false, isOutdated: state.outdated) }
                } else {
                    ForEach(state.results, id: \.id) { outcome in
                        if outcome.isDone { Finished(outcome: outcome, isOneOfMany: false, isOutdated: state.outdated) }
                        ForEach(outcome.warnings, id: \.self) { Warning(text: $0) }
                    }
                }
            }
            .padding(.horizontal, 16).padding(.vertical, 10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(.bar)
            .overlay(alignment: .top) { Divider() }
        }
    }
}

private struct Finished: View {
    let outcome: Outcome
    let isOneOfMany: Bool
    let isOutdated: Bool
    @Environment(\.dynamicTypeSize) private var letters

    var body: some View {
        let layout = letters.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading)) : AnyLayout(HStackLayout(spacing: 10))
        layout {
            Facts(outcome: outcome, isOneOfMany: isOneOfMany, isOutdated: isOutdated)
            if !letters.isAccessibilitySize { Spacer(minLength: 0) }
            Takers(outcome: outcome, isOneOfMany: isOneOfMany, isOutdated: isOutdated)
        }
    }
}

/// What came of a picture.
struct Facts: View {
    let outcome: Outcome
    let isOneOfMany: Bool
    /// It no longer belongs to what's asked for, so it can't be taken along.
    let isOutdated: Bool

    var body: some View {
        HStack(spacing: 10) {
            Thumbnail(outcome: outcome)
            VStack(alignment: .leading, spacing: 1) {
                if isOneOfMany { Text(outcome.name).font(.caption).foregroundStyle(.secondary).lineLimit(2).truncationMode(.middle) }
                Text(outcome.facts).font(.subheadline.weight(.semibold)).monospacedDigit()
                if let meets = outcome.meets { Text(meets).font(.caption).foregroundStyle(.secondary) }
            }
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityElement(children: .combine)
        }
        .disabled(isOutdated)
        .opacity(isOutdated ? 0.5 : 1)
    }
}

/// The buttons that take it along.
private struct Takers: View {
    let outcome: Outcome
    let isOneOfMany: Bool
    let isOutdated: Bool
    @EnvironmentObject private var model: AppModel

    var body: some View {
        HStack(spacing: 10) {
            ShareButton(title: model.words.share) { model.file(of: outcome) }.buttonStyle(.bordered)
            // Of several, "Save all" is the one that stands out.
            SaveButton(title: model.words.save, isMain: !isOneOfMany, outcomes: [outcome])
        }
        .disabled(isOutdated)
        .opacity(isOutdated ? 0.5 : 1)
    }
}

private struct SaveButton: View {
    let title: String
    let isMain: Bool
    let outcomes: [Outcome]
    @EnvironmentObject private var model: AppModel

    var body: some View {
        if isMain {
            button.buttonStyle(.borderedProminent).tint(Color(cgColor: .ink)).fontWeight(.semibold)
        } else {
            button.buttonStyle(.bordered)
        }
    }

    @ViewBuilder private var button: some View {
        #if os(iOS)
        Menu(title) {
            Button { model.saveToPhotos(outcomes) } label: { Label(model.words.saveToPhotos, systemImage: "photo") }
            Button { model.saveToFiles(outcomes) } label: { Label(model.words.saveToFiles, systemImage: "folder") }
        }
        .fixedSize()
        #else
        Button(title) { if let one = outcomes.first, outcomes.count == 1 { model.save(one) } else { model.saveAll() } }.fixedSize()
        #endif
    }
}

/// Opens the finished picture, and can be dragged into another app.
private struct Thumbnail: View {
    let outcome: Outcome
    @EnvironmentObject private var model: AppModel
    @Environment(\.displayScale) private var scale
    @State private var image: CGImage?
    @State private var shown: URL?

    private let side: CGFloat = 52

    var body: some View {
        Button {
            shown = model.file(of: outcome)
        } label: {
            ZStack {
                Color.secondary.opacity(0.15)
                if let image { Image(decorative: image, scale: scale).resizable().scaledToFit() }
            }
            .frame(width: side, height: side)
            .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(model.words.look)
        .help(model.words.look)
        .quickLookPreview($shown)
        .onDrag {
            let file = model.file(of: outcome).flatMap(NSItemProvider.init(contentsOf:)) ?? NSItemProvider()
            // Otherwise the Finder calls it "JPEG image". It adds the ending by itself.
            file.suggestedName = (outcome.name as NSString).deletingPathExtension
            return file
        }
        .task(id: outcome.id) {
            image = await Thumbnails.shared.picture(of: outcome.id, from: model.core, side: UInt32(side * scale))
        }
    }
}

/// One after the other, as each takes the memory of its whole picture for a moment.
private actor Thumbnails {
    static let shared = Thumbnails()

    func picture(of id: UInt32, from core: CropTop, side: UInt32) -> CGImage? {
        // Not for one that was scrolled away meanwhile.
        Task.isCancelled ? nil : core.picture(id: id, side: side).flatMap(CGImage.of)
    }
}
