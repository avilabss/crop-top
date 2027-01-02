import SwiftUI

/// What changes with every movement of a finger, and so apart from the rest of the state.
@MainActor
final class FrameModel: ObservableObject {
    @Published private(set) var zoom = 1.0
    var image: CGImage?

    /// After a change that came from outside the stage. Also with the same zoom, as the stage then asks the core for all the rest.
    func changed(to view: FrameView) { zoom = view.zoom }

    /// After one that the stage has drawn already.
    fileprivate func moved(to view: FrameView) {
        if zoom != view.zoom { zoom = view.zoom }
    }
}

/// The frame to crop in. Where things are comes from the core; this draws them and passes on hands and keys.
struct CropStage {
    @ObservedObject var frame: FrameModel
    let core: CropTop
    let words: Words
    /// For the keys and menus that every app has.
    let copy: () -> Void
    let paste: () -> Void
    let canCopy: Bool

    @MainActor
    fileprivate func update(_ stage: StageView, _ environment: EnvironmentValues) {
        stage.stage = self
        core.setCalm(calm: environment.accessibilityReduceMotion)
        stage.drawing.show(in: environment.colorScheme, scale: environment.displayScale)
        stage.put(core.frame())
        // SwiftUI can't hide it, as it says for itself what it is.
        #if os(iOS)
        stage.isAccessibilityElement = frame.image != nil
        #else
        stage.setAccessibilityElement(frame.image != nil)
        #endif
    }
}

/// How far beside a corner or an edge a press still counts as on it.
private enum Reach {
    /// A little more than the marks at the corners are thick, for a mouse that is about right.
    static let pointer = 14.0
    /// Apple asks for 44 points for a finger, 22 to each side, and here it covers what it wants to take hold of.
    static let finger = 28.0
}

/// 10 percent for each press of a key, and for each step of a screen reader.
private let zoomStep = 1.1
/// 20 percent for each notch of a mouse's wheel.
private let notch = 1.2

extension StageView {
    /// Draws it, and goes on by itself for as long as something is on its way.
    fileprivate func put(_ view: FrameView) {
        guard let frame = stage?.frame else { return }
        // Together: after a turn both are other ones, and one without the other would show for a moment.
        drawing.image = frame.image
        drawing.show(view)
        clock.isRunning = view.gliding && window != nil
        frame.moved(to: view)
    }

    fileprivate func glide(_ seconds: Double) {
        guard let core = stage?.core else { return }
        put(core.glide(seconds: seconds))
    }

    fileprivate func zoom(by times: Double) {
        guard let core = stage?.core else { return }
        put(core.zoomTo(zoom: core.frame().zoom * times))
    }

    fileprivate func nudge(_ x: Double, _ y: Double, resize: Bool) {
        guard let core = stage?.core else { return }
        put(core.nudge(x: x, y: y, resize: resize))
    }

    /// For a screen reader.
    fileprivate func adjust(_ x: Double, _ y: Double, resize: Bool) {
        guard let core = stage?.core else { return }
        put(core.adjust(x: x, y: y, resize: resize))
    }

    fileprivate func setRoom() {
        guard let core = stage?.core else { return }
        // Later, as this comes while SwiftUI lays out its views, which mustn't change anything they show.
        drawing.show(core.setRoom(width: bounds.width, height: bounds.height))
        DispatchQueue.main.async { [weak self] in self?.put(core.frame()) }
    }
}

#if os(iOS)
extension CropStage: UIViewRepresentable {
    func makeUIView(context: Context) -> StageView { StageView() }
    func updateUIView(_ view: StageView, context: Context) { update(view, context.environment) }
}

final class StageView: UIView, UIGestureRecognizerDelegate, UIPointerInteractionDelegate {
    fileprivate let drawing = StageDrawing()
    fileprivate lazy var clock = FrameClock(of: self) { [weak self] in self?.glide($0) }
    fileprivate var stage: CropStage?
    private var fingers: [UITouch: UInt32] = [:]

    init() {
        super.init(frame: .zero)
        layer.addSublayer(drawing.layer)
        isMultipleTouchEnabled = true
        accessibilityTraits = .adjustable
        // A trackpad's two fingers and a mouse's wheel, which never become touches.
        let scroll = UIPanGestureRecognizer(target: self, action: #selector(scrolled))
        scroll.allowedScrollTypesMask = .all
        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinched))
        for gesture in [scroll, pinch] {
            gesture.delegate = self
            addGestureRecognizer(gesture)
        }
        addInteraction(UIPointerInteraction(delegate: self))
    }

    override func didMoveToWindow() {
        // So that the keys for "Paste" work from the start.
        becomeFirstResponder()
        if let core = stage?.core { put(core.frame()) }
    }

    required init?(coder: NSCoder) { nil }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard drawing.layer.frame != layer.bounds else { return }
        drawing.layer.frame = layer.bounds
        setRoom()
    }

    // Hands

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        // Also puts the keyboard of a field away.
        becomeFirstResponder()
        for touch in touches {
            let free = (0...).first { !fingers.values.contains($0) }!
            fingers[touch] = free
            let (at, reach) = (touch.location(in: self), touch.type == .direct ? Reach.finger : Reach.pointer)
            if let core = stage?.core { put(core.press(pointer: free, x: at.x, y: at.y, reach: reach)) }
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            guard let finger = fingers[touch], let core = stage?.core else { continue }
            let at = touch.location(in: self)
            put(core.drag(pointer: finger, x: at.x, y: at.y))
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            guard let finger = fingers.removeValue(forKey: touch), let core = stage?.core else { continue }
            put(core.release(pointer: finger))
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { touchesEnded(touches, with: event) }

    func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldReceive event: UIEvent) -> Bool {
        event.type == (gesture is UIPinchGestureRecognizer ? .transform : .scroll)
    }

    @objc private func scrolled(_ scroll: UIPanGestureRecognizer) {
        let by = scroll.translation(in: self)
        scroll.setTranslation(.zero, in: self)
        if let core = stage?.core { put(core.moveBy(dx: by.x, dy: by.y)) }
    }

    @objc private func pinched(_ pinch: UIPinchGestureRecognizer) {
        let at = pinch.location(in: self)
        if let core = stage?.core { put(core.zoomAt(x: at.x, y: at.y, times: pinch.scale)) }
        pinch.scale = 1
    }

    /// On a corner or an edge the pointer becomes a ring, to say that it can take hold there.
    func pointerInteraction(_: UIPointerInteraction, regionFor request: UIPointerRegionRequest, defaultRegion _: UIPointerRegion)
        -> UIPointerRegion?
    {
        let at = request.location
        guard stage?.core.grip(x: at.x, y: at.y, reach: Reach.pointer) != [0, 0] else { return nil }
        return UIPointerRegion(rect: CGRect(x: at.x, y: at.y, width: 0, height: 0).insetBy(dx: -Reach.pointer, dy: -Reach.pointer))
    }

    func pointerInteraction(_: UIPointerInteraction, styleFor region: UIPointerRegion) -> UIPointerStyle? {
        let ring = CGRect(origin: .zero, size: region.rect.size)
        return UIPointerStyle(shape: .roundedRect(ring, radius: Reach.pointer))
    }

    // Keys

    override var canBecomeFirstResponder: Bool { true }
    override var canBecomeFocused: Bool { stage?.frame.image != nil }

    override var keyCommands: [UIKeyCommand]? {
        let arrows = [UIKeyCommand.inputLeftArrow, UIKeyCommand.inputRightArrow, UIKeyCommand.inputUpArrow, UIKeyCommand.inputDownArrow]
        let commands = arrows.flatMap { arrow in
            [UIKeyModifierFlags(), .shift].map { UIKeyCommand(input: arrow, modifierFlags: $0, action: #selector(arrowPressed)) }
        } + ["+", "=", "-"].map { UIKeyCommand(input: $0, modifierFlags: [], action: #selector(zoomPressed)) }
        // Otherwise they move the focus.
        commands.forEach { $0.wantsPriorityOverSystemBehavior = true }
        return commands
    }

    @objc private func arrowPressed(_ key: UIKeyCommand) {
        let (x, y): (Double, Double) = switch key.input {
        case UIKeyCommand.inputLeftArrow: (-1, 0)
        case UIKeyCommand.inputRightArrow: (1, 0)
        case UIKeyCommand.inputUpArrow: (0, -1)
        default: (0, 1)
        }
        nudge(x, y, resize: key.modifierFlags.contains(.shift))
    }

    @objc private func zoomPressed(_ key: UIKeyCommand) { zoom(by: key.input == "-" ? 1 / zoomStep : zoomStep) }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        switch action {
        case #selector(copy(_:)): stage?.canCopy == true
        case #selector(paste(_:)): UIPasteboard.general.hasImages || UIPasteboard.general.hasStrings || UIPasteboard.general.hasURLs
        default: super.canPerformAction(action, withSender: sender)
        }
    }

    override func copy(_ sender: Any?) { stage?.copy() }
    override func paste(_ sender: Any?) { stage?.paste() }

    // Screen readers

    override var accessibilityLabel: String? { get { stage?.words.crop } set {} }
    override var accessibilityHint: String? { get { stage?.words.how } set {} }
    override var accessibilityValue: String? { get { stage?.core.cropPlace() } set {} }
    override func accessibilityIncrement() { zoom(by: zoomStep) }
    override func accessibilityDecrement() { zoom(by: 1 / zoomStep) }

    /// With three fingers, as VoiceOver moves whatever is larger than its place. The picture goes along with the fingers.
    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        switch direction {
        case .left: adjust(1, 0, resize: false)
        case .right: adjust(-1, 0, resize: false)
        case .up: adjust(0, 1, resize: false)
        case .down: adjust(0, -1, resize: false)
        default: return false
        }
        UIAccessibility.post(notification: .pageScrolled, argument: accessibilityValue)
        return true
    }

    override var accessibilityCustomActions: [UIAccessibilityCustomAction]? {
        get { stage?.moves.map { move in UIAccessibilityCustomAction(name: move.name) { [weak self] _ in self?.make(move) ?? false } } }
        set {}
    }
}
#else
extension CropStage: NSViewRepresentable {
    func makeNSView(context: Context) -> StageView { StageView() }
    func updateNSView(_ view: StageView, context: Context) { update(view, context.environment) }
}

final class StageView: NSView, NSMenuItemValidation {
    fileprivate let drawing = StageDrawing()
    fileprivate lazy var clock = FrameClock(of: self) { [weak self] in self?.glide($0) }
    fileprivate var stage: CropStage?
    /// The mouse, of which there is one.
    private let pointer: UInt32 = 0

    init() {
        super.init(frame: .zero)
        layer = drawing.layer
        drawing.layer.isGeometryFlipped = true
        wantsLayer = true
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseMoved, .cursorUpdate, .activeInKeyWindow, .inVisibleRect], owner: self))
        setAccessibilityRole(.slider)
    }

    required init?(coder: NSCoder) { nil }

    override var isFlipped: Bool { true }

    override func viewDidMoveToWindow() {
        // So that the keys for "Paste" work from the start.
        window?.initialFirstResponder = self
        if let core = stage?.core { put(core.frame()) }
    }

    override func setFrameSize(_ size: NSSize) {
        guard size != frame.size else { return }
        super.setFrameSize(size)
        setRoom()
    }

    // Hands

    private func place(_ event: NSEvent) -> CGPoint { convert(event.locationInWindow, from: nil) }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let at = place(event)
        if let core = stage?.core { put(core.press(pointer: pointer, x: at.x, y: at.y, reach: Reach.pointer)) }
        if cursor(at: at) == .openHand { NSCursor.closedHand.set() }
    }

    override func mouseDragged(with event: NSEvent) {
        let at = place(event)
        if let core = stage?.core { put(core.drag(pointer: pointer, x: at.x, y: at.y)) }
    }

    override func mouseUp(with event: NSEvent) {
        if let core = stage?.core { put(core.release(pointer: pointer)) }
        cursor(at: place(event)).set()
    }

    override func scrollWheel(with event: NSEvent) {
        guard let core = stage?.core else { return }
        let isZoom = event.modifierFlags.contains(.command) || !event.hasPreciseScrollingDeltas
        if isZoom {
            // A trackpad tells of points, about 50 of which feel like one notch of a wheel.
            let notches = event.hasPreciseScrollingDeltas ? event.scrollingDeltaY / 50 : event.scrollingDeltaY
            let at = place(event)
            put(core.zoomAt(x: at.x, y: at.y, times: pow(notch, notches)))
        } else {
            put(core.moveBy(dx: event.scrollingDeltaX, dy: event.scrollingDeltaY))
        }
    }

    override func magnify(with event: NSEvent) {
        let at = place(event)
        if let core = stage?.core { put(core.zoomAt(x: at.x, y: at.y, times: 1 + event.magnification)) }
    }

    override func mouseMoved(with event: NSEvent) { cursor(at: place(event)).set() }
    override func cursorUpdate(with event: NSEvent) { cursor(at: place(event)).set() }

    private func cursor(at place: CGPoint) -> NSCursor {
        guard let grip = stage?.core.grip(x: place.x, y: place.y, reach: Reach.pointer), stage?.frame.image != nil else { return .arrow }
        let (across, down) = (grip[0], grip[1])
        if (across, down) == (0, 0) { return .openHand }
        if #available(macOS 15, *) {
            let position: NSCursor.FrameResizePosition = switch (across, down) {
            case (-1, -1): .topLeft
            case (0, -1): .top
            case (1, -1): .topRight
            case (-1, 0): .left
            case (1, 0): .right
            case (-1, 1): .bottomLeft
            case (0, 1): .bottom
            default: .bottomRight
            }
            return .frameResize(position: position, directions: .all)
        }
        // Older ones have no cursor for a corner.
        return across == 0 ? .resizeUpDown : down == 0 ? .resizeLeftRight : .crosshair
    }

    // Keys

    override var acceptsFirstResponder: Bool { true }

    /// With a ring only for whoever comes here by the keyboard. Otherwise it would be around the picture from the start.
    override func becomeFirstResponder() -> Bool {
        focusRingType = NSApplication.shared.currentEvent?.type == .keyDown ? .default : .none
        return super.becomeFirstResponder()
    }

    override var focusRingMaskBounds: NSRect { stage?.frame.image == nil ? .zero : bounds }
    override func drawFocusRingMask() { focusRingMaskBounds.fill() }

    override func keyDown(with event: NSEvent) {
        let resize = event.modifierFlags.contains(.shift)
        guard event.modifierFlags.isDisjoint(with: [.command, .option, .control]) else { return super.keyDown(with: event) }
        switch event.specialKey {
        case .leftArrow: nudge(-1, 0, resize: resize)
        case .rightArrow: nudge(1, 0, resize: resize)
        case .upArrow: nudge(0, -1, resize: resize)
        case .downArrow: nudge(0, 1, resize: resize)
        default:
            switch event.characters {
            case "+", "=": zoom(by: zoomStep)
            case "-": zoom(by: 1 / zoomStep)
            default: super.keyDown(with: event)
            }
        }
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool { item.action != #selector(copy(_:)) || stage?.canCopy == true }
    @objc func copy(_ sender: Any?) { stage?.copy() }
    @objc func paste(_ sender: Any?) { stage?.paste() }

    // Screen readers

    override func accessibilityLabel() -> String? { stage?.words.crop }
    override func accessibilityHelp() -> String? { stage?.words.how }
    override func accessibilityValue() -> Any? { stage?.core.cropPlace() }
    override func accessibilityPerformIncrement() -> Bool { zoom(by: zoomStep); return true }
    override func accessibilityPerformDecrement() -> Bool { zoom(by: 1 / zoomStep); return true }

    override func accessibilityCustomActions() -> [NSAccessibilityCustomAction]? {
        stage?.moves.map { move in NSAccessibilityCustomAction(name: move.name) { [weak self] in self?.make(move) ?? false } }
    }
}
#endif

// What a hand or the arrow keys do, for a screen reader to offer by name

private struct Move {
    let name: String
    let x: Double
    let y: Double
    var resize = false
}

private extension CropStage {
    var moves: [Move] {
        [
            Move(name: words.cropLeft, x: -1, y: 0), Move(name: words.cropRight, x: 1, y: 0),
            Move(name: words.cropUp, x: 0, y: -1), Move(name: words.cropDown, x: 0, y: 1),
            Move(name: words.cropWider, x: 1, y: 0, resize: true), Move(name: words.cropNarrower, x: -1, y: 0, resize: true),
            Move(name: words.cropTaller, x: 0, y: 1, resize: true), Move(name: words.cropShorter, x: 0, y: -1, resize: true),
        ]
    }
}

private extension StageView {
    func make(_ move: Move) -> Bool {
        adjust(move.x, move.y, resize: move.resize)
        if let place = stage?.core.cropPlace() { announce(place) }
        return true
    }
}
