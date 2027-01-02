import SwiftUI

/// What to make of the picture, and below it, always in sight, what came of it.
struct Choices: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dynamicTypeSize) private var letters

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    // Also in the empty page, where it says why a picture couldn't be opened.
                    if model.state.stage != .many, letters.isAccessibilitySize {
                        // The largest letters would leave no room for anything else beside the buttons that stay in sight.
                        ForEach(model.state.results, id: \.id) { outcome in
                            if outcome.isDone { Facts(outcome: outcome, isOneOfMany: false, isOutdated: model.state.outdated) }
                            ForEach(outcome.warnings, id: \.self) { Warning(text: $0) }
                        }
                    }
                    if let partly = model.state.partly { Warning(text: partly) }
                    ShapeChoice(chosen: model.state.settings.shape, isFree: model.state.settings.sidesSayTheShape)
                    SizeChoice(settings: model.state.settings)
                    FileSizeChoice(settings: model.state.settings)
                    FormatChoice(chosen: model.state.settings.format)
                    if model.state.stage == .one {
                        ForEach(model.state.results, id: \.id) { Notes(outcome: $0) }
                    }
                }
                .padding(16)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .scrollDismissesKeyboard(.interactively)
            ResultBar()
        }
    }
}

private struct ShapeChoice: View {
    let chosen: CropTopShape?
    /// Width and height together already say the shape, so none of these does.
    let isFree: Bool
    @EnvironmentObject private var model: AppModel

    var body: some View {
        ChoiceGrid(title: model.words.shape, isLong: true) {
            ForEach([nil] + model.offer.shapes.map(Optional.init), id: \.self) { shape in
                let isChosen = !isFree && shape == chosen
                Button {
                    model.change { $0.chooseShape(shape: shape) }
                } label: {
                    VStack(spacing: 4) {
                        Outline(shape: shape)
                        Text(shape.map { "\($0.across) × \($0.down)" } ?? model.words.anyShape).font(.footnote).lineLimit(1)
                            .minimumScaleFactor(0.7)
                    }
                    .padding(.vertical, 8)
                }
                .buttonStyle(ChoiceStyle(isChosen: isChosen))
                .accessibilityAddTraits(isChosen ? .isSelected : [])
            }
        }
    }
}

/// The shape itself, in a square that keeps all buttons the same height.
private struct Outline: View {
    let shape: CropTopShape?

    var body: some View {
        let (across, down) = shape.map { (CGFloat($0.across), CGFloat($0.down)) } ?? (1, 1)
        let side: CGFloat = 20
        RoundedRectangle(cornerRadius: 2)
            .strokeBorder(style: StrokeStyle(lineWidth: 2, dash: shape == nil ? [3] : []))
            .frame(width: across / max(across, down) * side, height: down / max(across, down) * side)
            .frame(height: side)
            .accessibilityHidden(true)
    }
}

private struct SizeChoice: View {
    let settings: SettingsState
    @EnvironmentObject private var model: AppModel
    @State private var isPrint = false

    var body: some View {
        let words = model.words
        Titled(title: words.size) {
            Beside {
                Entry(name: words.width, state: settings.width, text: model.type(.width))
                Entry(name: words.height, state: settings.height, text: model.type(.height))
                Named(name: words.unit) {
                    Picker(words.unit, selection: Binding { settings.unit } set: { unit in model.change { $0.chooseUnit(unit: unit) } }) {
                        Text(words.pixels).tag(Unit.pixels)
                        Text(verbatim: "mm").tag(Unit.millimetres)
                        Text(verbatim: "cm").tag(Unit.centimetres)
                        Text(words.inches).tag(Unit.inches)
                    }
                }
            }
            Problems(of: [settings.width, settings.height])
            DisclosureGroup(isExpanded: Binding { isPrint || settings.dpi.problem != nil } set: { isPrint = $0 }) {
                Entry(name: words.resolution, state: settings.dpi, text: model.type(.dpi)).frame(maxWidth: 160)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.top, 4)
                Problems(of: [settings.dpi])
            } label: {
                // On a Mac only the small triangle would react.
                Text(words.print).font(.subheadline).foregroundStyle(Color.secondary).onTapGesture { isPrint.toggle() }
            }
        }
    }
}

private struct FileSizeChoice: View {
    let settings: SettingsState
    @EnvironmentObject private var model: AppModel

    var body: some View {
        let words = model.words
        Titled(title: words.fileSize) {
            Beside {
                Entry(name: words.atLeast, state: settings.min, text: model.type(.minSize))
                Entry(name: words.atMost, state: settings.max, text: model.type(.maxSize))
                Named(name: words.unit) {
                    Picker(words.unit, selection: Binding { settings.fileUnit } set: { unit in model.change { $0.chooseFileUnit(unit: unit) } }) {
                        Text(verbatim: "KB").tag(FileUnit.kb)
                        Text(verbatim: "MB").tag(FileUnit.mb)
                    }
                }
            }
            Problems(of: [settings.min, settings.max])
        }
    }
}

private struct FormatChoice: View {
    let chosen: Format
    @EnvironmentObject private var model: AppModel
    @State private var isOpen = false

    var body: some View {
        let (all, common) = (model.offer.formats, Int(model.offer.commonFormats))
        let isMore = isOpen || !all.prefix(common).contains { $0.format == chosen }
        ChoiceGrid(title: model.words.format) {
            ForEach(all.prefix(common), id: \.format, content: button)
            Button(model.words.more) { isOpen = !isMore }.buttonStyle(ChoiceStyle(isChosen: false))
                .accessibilityAddTraits(isMore ? .isSelected : [])
            if isMore { ForEach(all.dropFirst(common), id: \.format, content: button) }
        }
    }

    private func button(_ format: FormatOffer) -> some View {
        Button(format.name) { model.change { $0.chooseFormat(format: format.format) } }
            .buttonStyle(ChoiceStyle(isChosen: format.format == chosen))
            .accessibilityAddTraits(format.format == chosen ? .isSelected : [])
    }
}

private struct Titled<Content: View>: View {
    let title: String
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title).font(.headline).accessibilityAddTraits(.isHeader)
            content
        }
    }
}

private struct ChoiceGrid<Content: View>: View {
    let title: String
    /// Too many for the small screen of a phone, where they stand in one row to be pushed along.
    var isLong = false
    @ViewBuilder let content: Content
    @Environment(\.dynamicTypeSize) private var letters

    var body: some View {
        Titled(title: title) {
            if isLong && isPhone {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) { content.frame(minWidth: 72) }.padding(.horizontal, 16)
                }
                .padding(.horizontal, -16)
            } else {
                LazyVGrid(columns: Array(repeating: GridItem(spacing: 6), count: letters.isAccessibilitySize ? 2 : 4), spacing: 6) { content }
            }
        }
    }

    private var isPhone: Bool {
        #if os(iOS)
        UIDevice.current.userInterfaceIdiom == .phone
        #else
        false
        #endif
    }
}

/// In a row, or below each other where large letters need the room.
private struct Beside<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.dynamicTypeSize) private var letters

    var body: some View {
        if letters.isAccessibilitySize {
            VStack(alignment: .leading, spacing: 8) { content }
        } else {
            HStack(alignment: .bottom, spacing: 10) { content }
        }
    }
}

/// With its name above it, as an empty field shows what it will be.
private struct Named<Content: View>: View {
    let name: String
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(name).font(.caption).foregroundStyle(.secondary).accessibilityHidden(true)
            content.labelsHidden().pickerStyle(.menu)
        }
    }
}

private struct Entry: View {
    let name: String
    let state: FieldState
    let text: Binding<String>
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Named(name: name) {
            TextField(name, text: text, prompt: Text(state.hint))
                .textFieldStyle(.roundedBorder)
                .monospacedDigit()
                .overlay {
                    if state.problem != nil {
                        RoundedRectangle(cornerRadius: 6).strokeBorder(Color(cgColor: scheme.warning), lineWidth: 2)
                    }
                }
                #if os(iOS)
                .keyboardType(.decimalPad)
                #endif
                .accessibilityLabel(name)
        }
    }
}

private struct Problems: View {
    let problems: [String]

    init(of fields: [FieldState]) { problems = fields.compactMap(\.problem) }

    var body: some View {
        ForEach(problems, id: \.self) { problem in Warning(text: problem).onAppear { announce(problem) } }
    }
}
