import UIKit

/// The sky's layer, drawn live by Metal and drifting slowly while it can
/// be seen. Holds a still frame under Reduce Motion, in Low Power Mode and
/// while the app is in the background. Without Metal, a plain gradient.
final class SkyMetalView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    private var metal: CAMetalLayer { layer as! CAMetalLayer }
    private let gradient = CAGradientLayer()

    /// sRGB colours; drawn at once when they change.
    var colors: [SIMD3<Float>] = [] {
        didSet { if colors != oldValue { colorsChanged() } }
    }
    /// Film grain over everything, 0 to 1.
    var grain: Float = 0.3 {
        didSet { if grain != oldValue { drawFrame() } }
    }

    /// Animation seconds per real second.
    private static let speed = 0.2
    /// Animation seconds shown so far; resumes where it paused.
    private var time = 0.0
    private var lastTick: CFTimeInterval?
    private var displayLink: CADisplayLink?
    private var isActive = true

    override init(frame: CGRect) {
        super.init(frame: frame)
        isUserInteractionEnabled = false
        if let renderer = SkyRenderer.shared {
            metal.device = renderer.device
            metal.pixelFormat = SkyRenderer.pixelFormat
            metal.colorspace = CGColorSpace(name: CGColorSpace.sRGB)
            metal.framebufferOnly = true
            metal.isOpaque = true
        } else {
            gradient.startPoint = CGPoint(x: 0.5, y: 0)
            gradient.endPoint = CGPoint(x: 0.5, y: 1)
            layer.addSublayer(gradient)
        }
        let center = NotificationCenter.default
        for name in [UIAccessibility.reduceMotionStatusDidChangeNotification, Notification.Name.NSProcessInfoPowerStateDidChange] {
            center.addObserver(self, selector: #selector(conditionsChanged), name: name, object: nil)
        }
        center.addObserver(self, selector: #selector(resigned), name: UIApplication.didEnterBackgroundNotification, object: nil)
        center.addObserver(self, selector: #selector(resumed), name: UIApplication.willEnterForegroundNotification, object: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    private func colorsChanged() {
        if SkyRenderer.shared == nil, let first = colors.first, let last = colors.dropFirst().first {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            gradient.colors = [first, last].map {
                UIColor(red: CGFloat($0.x), green: CGFloat($0.y), blue: CGFloat($0.z), alpha: 1).cgColor
            }
            CATransaction.commit()
        }
        drawFrame()
    }

    private var shouldAnimate: Bool {
        guard SkyRenderer.shared != nil, window != nil, isActive, !isHidden, bounds.width >= 1, bounds.height >= 1 else { return false }
        return !UIAccessibility.isReduceMotionEnabled && !ProcessInfo.processInfo.isLowPowerModeEnabled
    }

    private func updateAnimation() {
        if shouldAnimate {
            guard displayLink == nil else { return }
            let link = CADisplayLink(target: self, selector: #selector(tick(_:)))
            // Slow colour drift: 30 frames a second is smooth enough.
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 30, preferred: 30)
            link.add(to: .main, forMode: .common)
            displayLink = link
            lastTick = nil
        } else {
            // The link holds its target: let go of it as soon as it stops.
            displayLink?.invalidate()
            displayLink = nil
            drawFrame()
        }
    }

    @objc private func tick(_ link: CADisplayLink) {
        if let lastTick {
            time += min(link.timestamp - lastTick, 0.1) * Self.speed
        }
        lastTick = link.timestamp
        drawFrame()
    }

    private func drawFrame() {
        guard let renderer = SkyRenderer.shared, metal.drawableSize.width >= 1, window != nil, colors.count >= 2 else { return }
        renderer.draw(colors, grain: grain, time: time, in: metal)
    }

    @objc private func conditionsChanged() { updateAnimation() }

    @objc private func resigned() {
        isActive = false
        updateAnimation()
    }

    @objc private func resumed() {
        isActive = true
        updateAnimation()
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        updateScale()
        updateAnimation()
    }

    private func updateScale() {
        let scale = window?.screen.scale ?? traitCollection.displayScale
        let size = CGSize(width: bounds.width * scale, height: bounds.height * scale)
        guard metal.drawableSize != size || metal.contentsScale != scale else { return }
        metal.contentsScale = scale
        metal.drawableSize = size
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        gradient.frame = bounds
        CATransaction.commit()
        updateScale()
        drawFrame()
        updateAnimation()
    }
}
