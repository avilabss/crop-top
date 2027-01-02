import QuartzCore
import SwiftUI

#if os(iOS)
typealias SystemView = UIView
#else
typealias SystemView = NSView
#endif

/// Tells of each frame that the screen is about to show, with the seconds since the last one. Only while it is wanted, as it keeps
/// the device awake.
@MainActor
final class FrameClock: NSObject {
    private weak var view: SystemView?
    private let tell: (Double) -> Void
    private var stop: (() -> Void)?
    private var last: CFTimeInterval?

    init(of view: SystemView, _ tell: @escaping (Double) -> Void) {
        self.view = view
        self.tell = tell
    }

    var isRunning: Bool {
        get { stop != nil }
        set {
            guard newValue != isRunning else { return }
            if newValue {
                start()
            } else {
                stop?()
                (stop, last) = (nil, nil)
            }
        }
    }

    private func start() {
        #if os(iOS)
        let link = CADisplayLink(target: self, selector: #selector(shows))
        #else
        guard #available(macOS 14, *) else {
            // Before that, a Mac tells of its frames only on another thread.
            let timer = Timer(timeInterval: 1 / 60, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.pass(CACurrentMediaTime()) }
            }
            RunLoop.main.add(timer, forMode: .common)
            stop = timer.invalidate
            return
        }
        guard let link = view?.displayLink(target: self, selector: #selector(shows)) else { return }
        #endif
        // Otherwise screens that show 120 a second stay at 60.
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        stop = link.invalidate
    }

    @available(macOS 14, *)
    @objc private func shows(_ link: CADisplayLink) { pass(link.targetTimestamp) }

    private func pass(_ now: CFTimeInterval) {
        // One frame for the first, whatever the screen.
        tell(last.map { now - $0 } ?? 1 / 60)
        if isRunning { last = now }
    }
}
