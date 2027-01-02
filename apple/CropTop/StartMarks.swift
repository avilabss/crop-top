import SwiftUI

/// The corners of a frame on the start screen, which try a few shapes until somebody uses the app. Where they are, and when to ask
/// for that again, comes from the core.
struct StartMarks {
    let core: CropTop
    /// Of what is in the middle.
    let inside: CGSize
    /// A picture or the mouse is over them.
    let isHeld: Bool
    let isCovered: Bool
    /// The core knows both. They are here so that the marks hear of each change.
    let settings: SettingsState
    let stage: Stage

    @MainActor
    fileprivate func update(_ view: StartMarksView, _ environment: EnvironmentValues) {
        core.setCalm(calm: environment.accessibilityReduceMotion)
        view.isAway = isCovered || environment.scenePhase == .background
        view.lines.contentsScale = environment.displayScale
        view.marks = self
        view.ask()
    }
}

final class StartMarksView: SystemView {
    fileprivate var marks: StartMarks?
    fileprivate var isAway = false
    fileprivate let lines = CAShapeLayer()
    private lazy var clock = FrameClock(of: self) { [weak self] _ in self?.ask() }
    private var timer: Timer?
    /// When the core was asked last. Nothing after a time out of sight, which doesn't count.
    private var last: CFTimeInterval?

    private var isSeen: Bool {
        #if os(iOS)
        window != nil && !isAway
        #else
        window?.occlusionState.contains(.visible) == true && !isAway
        #endif
    }

    /// Draws them, and asks again by itself for as long as they play.
    fileprivate func ask() {
        timer?.invalidate()
        guard let marks, isSeen, !bounds.isEmpty else {
            clock.isRunning = false
            last = nil
            return
        }
        // Not what the frame clock says: between two frames other changes ask too, and that time would count twice.
        let now = CACurrentMediaTime()
        let view = marks.core.marks(
            seconds: last.map { now - $0 } ?? 0, width: bounds.width, height: bounds.height, insideWidth: marks.inside.width,
            insideHeight: marks.inside.height, isHeld: marks.isHeld)
        last = now
        CATransaction.begin()
        // Otherwise the layer would glide by itself too.
        CATransaction.setDisableActions(true)
        lines.path = view.long > 0 ? .marks(around: CGRect(view.place), long: view.long) : nil
        CATransaction.commit()
        clock.isRunning = view.wait == 0
        guard let wait = view.wait, wait > 0 else { return }
        let timer = Timer(timeInterval: wait, repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.ask() } }
        // Seconds, which nobody notices here, and the system can wake up for several things at once.
        timer.tolerance = 0.1
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
    }

    private func begin(on layer: CALayer) {
        layer.addSublayer(lines)
        lines.fillColor = nil
        lines.strokeColor = CGColor(gray: 1, alpha: 1)
        lines.lineWidth = CGPath.markThickness
    }

    required init?(coder: NSCoder) { nil }

    #if os(iOS)
    init() {
        super.init(frame: .zero)
        begin(on: layer)
    }

    override func didMoveToWindow() { ask() }

    override func layoutSubviews() {
        super.layoutSubviews()
        ask()
    }
    #else
    init() {
        super.init(frame: .zero)
        let layer = CALayer()
        layer.isGeometryFlipped = true
        self.layer = layer
        wantsLayer = true
        begin(on: layer)
    }

    override func viewDidMoveToWindow() {
        let (center, name) = (NotificationCenter.default, NSWindow.didChangeOcclusionStateNotification)
        center.removeObserver(self, name: name, object: nil)
        if let window { center.addObserver(self, selector: #selector(sightChanged), name: name, object: window) }
        ask()
    }

    @objc private func sightChanged() { ask() }

    override func setFrameSize(_ size: NSSize) {
        guard size != frame.size else { return }
        super.setFrameSize(size)
        ask()
    }
    #endif
}

#if os(iOS)
extension StartMarks: UIViewRepresentable {
    func makeUIView(context: Context) -> StartMarksView { StartMarksView() }
    func updateUIView(_ view: StartMarksView, context: Context) { update(view, context.environment) }
}
#else
extension StartMarks: NSViewRepresentable {
    func makeNSView(context: Context) -> StartMarksView { StartMarksView() }
    func updateNSView(_ view: StartMarksView, context: Context) { update(view, context.environment) }
}
#endif
