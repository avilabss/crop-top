import QuartzCore
import SwiftUI

/// Draws the picture, what is cut off in the shade, and the marks of the icon around the crop. In layers, which the graphics chip
/// moves without drawing anything again.
@MainActor
final class StageDrawing {
    let layer = CALayer()
    /// All that turns together.
    private let turning = CALayer()
    private let picture = CALayer()
    private let shade = CAShapeLayer()
    private let outline = CAShapeLayer()
    private let thirds = CAShapeLayer()
    private let marks = CAShapeLayer()
    private var shown: FrameView?

    init() {
        layer.masksToBounds = true
        // A preview has more pixels than most stages, and would flicker without steps in between.
        picture.minificationFilter = .trilinear
        shade.fillRule = .evenOdd
        shade.opacity = 0.75
        let white = CGColor(gray: 1, alpha: 1)
        (outline.strokeColor, thirds.strokeColor) = (white, white)
        (outline.lineWidth, thirds.lineWidth) = (1, 1)
        thirds.opacity = 0.6
        marks.lineWidth = CGPath.markThickness
        for shape in [shade, outline, thirds, marks] {
            shape.fillColor = shape == shade ? white : nil
            shape.zPosition = 1
        }
        for part in [picture, shade, outline, thirds, marks] { turning.addSublayer(part) }
        // Lies on the top left corner without a size, so its transform counts from there.
        layer.addSublayer(turning)
    }

    var image: CGImage? {
        didSet {
            guard image !== oldValue else { return }
            still { picture.contents = image }
        }
    }

    func show(in scheme: ColorScheme, scale: CGFloat) {
        still {
            layer.backgroundColor = scheme.stage
            shade.fillColor = scheme.stage
            marks.strokeColor = scheme.accent
            for part in [shade, outline, thirds, marks] { part.contentsScale = scale }
        }
    }

    func show(_ view: FrameView) {
        guard view != shown else { return }
        shown = view
        let (all, crop) = (CGRect(view.picture), CGRect(view.crop))
        let shadePath = CGMutablePath()
        // Far beyond the stage, so that it needn't know its size.
        shadePath.addRect(crop.insetBy(dx: -10_000, dy: -10_000))
        shadePath.addRect(crop)
        still {
            picture.frame = all
            shade.path = shadePath
            outline.path = CGPath(rect: crop, transform: nil)
            marks.path = .marks(around: crop, onEdges: view.free)
            thirds.isHidden = !view.held
            if view.held { thirds.path = lines(in: crop) }
            turning.setAffineTransform(
                CGAffineTransform(translationX: crop.midX, y: crop.midY).rotated(by: view.angle * .pi / 180)
                    .translatedBy(x: -crop.midX, y: -crop.midY))
        }
    }

    /// Layers glide by themselves unless they are told not to, and here the core says where everything is at each moment.
    private func still(_ change: () -> Void) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        change()
        CATransaction.commit()
    }

    /// They help to place a picture while it moves.
    private func lines(in crop: CGRect) -> CGPath {
        let path = CGMutablePath()
        for share in [1.0 / 3, 2.0 / 3] {
            let (x, y) = (crop.minX + crop.width * share, crop.minY + crop.height * share)
            path.addLines(between: [CGPoint(x: x, y: crop.minY), CGPoint(x: x, y: crop.maxY)])
            path.addLines(between: [CGPoint(x: crop.minX, y: y), CGPoint(x: crop.maxX, y: y)])
        }
        return path
    }
}

extension CGRect {
    init(_ rect: Rect) { self.init(x: rect.x, y: rect.y, width: rect.width, height: rect.height) }
}

extension CGPath {
    /// This and the length are the same as on the website.
    static let markThickness: CGFloat = 4

    /// The icon's, just outside of a frame. On its edges too if these can be moved one by one.
    static func marks(around crop: CGRect, long: CGFloat = 24, onEdges: Bool = false) -> CGPath {
        let path = CGMutablePath()
        let around = crop.insetBy(dx: -markThickness / 2, dy: -markThickness / 2)
        // On a small crop they don't meet.
        let (across, down) = (min(long, around.width / 3), min(long, around.height / 3))
        for (x, right) in [(around.minX, 1.0), (around.maxX, -1.0)] {
            for (y, below) in [(around.minY, 1.0), (around.maxY, -1.0)] {
                path.addLines(between: [
                    CGPoint(x: x + right * across, y: y), CGPoint(x: x, y: y), CGPoint(x: x, y: y + below * down),
                ])
            }
        }
        guard onEdges else { return path }
        let (wide, high) = (min(across, around.width / 6), min(down, around.height / 6))
        for y in [around.minY, around.maxY] {
            path.addLines(between: [CGPoint(x: around.midX - wide / 2, y: y), CGPoint(x: around.midX + wide / 2, y: y)])
        }
        for x in [around.minX, around.maxX] {
            path.addLines(between: [CGPoint(x: x, y: around.midY - high / 2), CGPoint(x: x, y: around.midY + high / 2)])
        }
        return path
    }
}
