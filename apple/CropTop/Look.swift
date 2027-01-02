import SwiftUI

/// The icon's magenta is all that the look adds to the system's own.
extension ColorScheme {
    /// For marks and words, bright enough on either ground.
    var accent: CGColor { self == .dark ? .of(0xff74b0) : .ink }
    /// Around a picture is grey, or its own colours would look different from what they are.
    var stage: CGColor { self == .dark ? .of(0x101114) : .of(0xe6e7ea) }
    var warning: CGColor { self == .dark ? .of(0xffb574) : .of(0x8f4300) }
}

extension CGColor {
    /// Below white words, in the light and in the dark.
    static let ink = of(0xcf0063)

    fileprivate static func of(_ rgb: UInt32) -> CGColor {
        let channel = { (shift: UInt32) in CGFloat(rgb >> shift & 0xff) / 255 }
        return CGColor(srgbRed: channel(16), green: channel(8), blue: channel(0), alpha: 1)
    }
}

/// What people should know before they go on.
struct Warning: View {
    let text: String
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Text(text).font(.footnote).foregroundStyle(Color(cgColor: scheme.warning)).fixedSize(horizontal: false, vertical: true)
    }
}

/// One of several choices, which stays pressed for as long as it holds.
struct ChoiceStyle: ButtonStyle {
    let isChosen: Bool
    @Environment(\.colorScheme) private var scheme
    @Environment(\.isEnabled) private var isEnabled

    #if os(macOS)
    private let height: CGFloat = 28
    #else
    /// What a finger needs, by Apple's guidelines.
    private let height: CGFloat = 44
    #endif

    func makeBody(configuration: Configuration) -> some View {
        let accent = Color(cgColor: scheme.accent)
        let corners = RoundedRectangle(cornerRadius: 8, style: .continuous)
        configuration.label
            .fontWeight(isChosen ? .semibold : .regular)
            .foregroundStyle(isChosen ? accent : .primary)
            .padding(.horizontal, 6)
            .frame(maxWidth: .infinity, minHeight: height)
            .background(isChosen ? accent.opacity(0.12) : Color.secondary.opacity(0.12), in: corners)
            .overlay(corners.strokeBorder(isChosen ? accent : .clear, lineWidth: 2))
            .contentShape(corners)
            .opacity(configuration.isPressed || !isEnabled ? 0.6 : 1)
    }
}
