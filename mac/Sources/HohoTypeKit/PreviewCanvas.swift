import AppKit

/// The shadow of the candidate menu, drawn as
/// stacked rounded rectangles so it looks the same in any context: a window,
/// an offscreen bitmap at any scale. The real candidate window has the
/// system's window shadow instead; this stands for it in previews.
public enum CardShadow {
    struct Layer {
        var offsetY: CGFloat
        var blur: CGFloat
        var spread: CGFloat
        var alpha: CGFloat
    }

    /// `0 2px 6px -2px rgb(14 15 17/.08), 0 18px 44px -10px rgb(14 15 17/.36)`;
    /// dark: `0 18px 44px -10px rgb(0 0 0/.7)`.
    static func layers(dark: Bool) -> [Layer] {
        dark
            ? [Layer(offsetY: 18, blur: 44, spread: -10, alpha: 0.7)]
            : [Layer(offsetY: 2, blur: 6, spread: -2, alpha: 0.08),
               Layer(offsetY: 18, blur: 44, spread: -10, alpha: 0.36)]
    }

    /// Standard normal distribution function.
    private static func phi(_ x: Double) -> Double {
        0.5 * (1 + erf(x / 2.squareRoot()))
    }

    /// Draws the shadow of a card at `rect` (flipped coordinates, y down).
    public static func draw(_ rect: CGRect, radius: CGFloat, dark: Bool) {
        let color: (CGFloat) -> NSColor = { alpha in
            dark ? NSColor(white: 0, alpha: alpha)
                : NSColor(srgbRed: 14 / 255, green: 15 / 255, blue: 17 / 255, alpha: alpha)
        }
        for layer in layers(dark: dark) {
            let sigma = Double(layer.blur) / 2
            let steps = max(24, Int(4 * sigma))
            let reach = 2.5 * sigma
            let base = rect.offsetBy(dx: 0, dy: layer.offsetY)
                .insetBy(dx: -layer.spread, dy: -layer.spread)
            // From the outside in: each ring adds what the blur adds at its edge.
            var previous = 0.0
            for step in 0..<steps {
                let distance = reach - (2 * reach) * Double(step) / Double(steps - 1)
                let target = Double(layer.alpha) * (1 - phi(distance / sigma))
                let alpha = previous >= 1 ? 0 : 1 - (1 - target) / (1 - previous)
                previous = target
                guard alpha > 0.0005 else { continue }
                let grow = CGFloat(distance)
                let shape = base.insetBy(dx: -grow, dy: -grow)
                guard shape.width > 0, shape.height > 0 else { continue }
                let corner = max(0, min(radius + grow, min(shape.width, shape.height) / 2))
                color(CGFloat(alpha)).setFill()
                NSBezierPath(roundedRect: shape, xRadius: corner, yRadius: corner).fill()
            }
        }
    }
}

/// A text field with a word being typed, the candidate window under it and
/// the badge above it, placed by the input method's own rules. The windows
/// are the real views; the settings window and the preview tool show this.
public final class PreviewCanvas: NSView {
    public var settings = AppearanceSettings() { didSet { refresh() } }
    /// Candidates shown; the board shows 9, the settings window 6.
    public var mixedCount = 6 { didSet { refresh() } }
    /// The width to fill. On a narrow canvas, shorten the horizontal sample.
    public var minimumWidth: CGFloat = 0 { didSet { refresh() } }
    /// Called when the canvas needs another size.
    public var onSizeChange: ((CGSize) -> Void)?

    public let candidates = CandidateView()
    public let badge = StatusView()
    public private(set) var contentSize = CGSize.zero

    private var lineRect = CGRect.zero
    private var anchorX: CGFloat = 0

    public static let padding = CGSize(width: 28, height: 22)
    static let lineHeight: CGFloat = 26
    static let textFont: NSFont = NSFont(name: "PingFangHK-Regular", size: 17) ?? .systemFont(ofSize: 17)

    public override var isFlipped: Bool { true }
    public override var intrinsicContentSize: NSSize { contentSize }

    public override init(frame: NSRect) {
        super.init(frame: frame)
        addSubview(candidates)
        addSubview(badge)
        refresh()
    }

    public required init?(coder: NSCoder) {
        super.init(coder: coder)
        addSubview(candidates)
        addSubview(badge)
        refresh()
    }

    public static let mixedItems: [EngineReply.Candidate] = [
        .init(label: "1", text: "你好！", note: "自訂", pinned: true),
        .init(label: "2", text: "我", note: "速成"), .init(label: "3", text: "的", note: "速成"),
        .init(label: "4", text: "得", note: "速成"), .init(label: "5", text: "日", note: "日文"),
        .init(label: "6", text: "Hi", note: "英文"), .init(label: "7", text: "hi", note: "英文"),
        .init(label: "8", text: "等", note: "速成"), .init(label: "9", text: "特", note: "速成"),
    ]

    /// A manually pinned greeting followed by Quick, Japanese and English.
    var parts: (before: String, typing: String, list: CandidateList, state: TypingState) {
        let count = min(max(mixedCount, 1), Self.mixedItems.count)
        return ("", Self.mixedItems[0].text,
                CandidateList(
                    items: Array(Self.mixedItems.prefix(count)), highlighted: 0, page: 0,
                    pageCount: count == 9 ? 3 : 5, input: "hi"),
                TypingState(mode: .mixed, punctuation: .half))
    }

    private func refresh() {
        appearance = settings.colorMode.appearance
        let parts = self.parts
        candidates.settings = settings
        badge.settings = settings
        var sample = parts.list
        var candidatesSize = candidates.update(sample)
        let badgeSize = badge.update(parts.state)
        let showsBadge = settings.badge != .hidden
        badge.isHidden = !showsBadge

        let beforeWidth = ceil((parts.before as NSString).size(withAttributes: [.font: Self.textFont]).width)
        anchorX = Self.padding.width + beforeWidth
        if settings.arrangement == .horizontal && minimumWidth > 0 {
            let space = minimumWidth - anchorX - Self.padding.width
            while sample.items.count > 1 && candidatesSize.width > space {
                sample.items.removeLast()
                candidatesSize = candidates.update(sample)
            }
        }
        let lineTop = Self.padding.height + (showsBadge ? badgeSize.height + StatusPlacement.gap : 0)
        lineRect = CGRect(x: Self.padding.width, y: lineTop, width: 400, height: Self.lineHeight)
        // The input method's placement: the window 4 below the caret's line,
        // left edges at the start of the text being typed; the badge 4 above it.
        candidates.setFrameOrigin(CGPoint(x: anchorX, y: lineRect.maxY + PanelPlacement.gap))
        badge.setFrameOrigin(CGPoint(x: anchorX, y: lineTop - StatusPlacement.gap - badgeSize.height))

        let size = CGSize(
            width: max(minimumWidth, ceil(anchorX + candidatesSize.width + Self.padding.width)),
            height: ceil(candidates.frame.maxY + 34))
        if size != contentSize {
            contentSize = size
            setFrameSize(size)
            invalidateIntrinsicContentSize()
            onSizeChange?(size)
        }
        needsDisplay = true
    }

    var isDark: Bool {
        effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
    }

    public override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        needsDisplay = true
        candidates.needsDisplay = true
        badge.needsDisplay = true
    }

    public override func draw(_ dirtyRect: NSRect) {
        let surfaces = SurfaceColors.of(dark: isDark)
        let page = NSBezierPath(roundedRect: bounds, xRadius: 10, yRadius: 10)
        surfaces.page.color().setFill()
        page.fill()
        NSGraphicsContext.saveGraphicsState()
        page.addClip()

        let parts = self.parts
        let ink = surfaces.ink.color()
        let line = TextLine(parts.before + parts.typing, font: Self.textFont)
        let baseline = lineRect.midY + (line.ascent - line.descent) / 2
        let attributes: [NSAttributedString.Key: Any] = [.font: Self.textFont, .foregroundColor: ink]
        let ascent = Self.textFont.ascender
        (parts.before as NSString).draw(
            at: CGPoint(x: lineRect.minX, y: baseline - ascent), withAttributes: attributes)
        (parts.typing as NSString).draw(
            at: CGPoint(x: anchorX, y: baseline - ascent), withAttributes: attributes)
        let typed = ceil((parts.typing as NSString).size(withAttributes: [.font: Self.textFont]).width)
        ink.setFill()
        // The preedit's underline 4 below the baseline, then the caret.
        CGRect(x: anchorX, y: baseline + 3, width: typed, height: 1).fill()
        CGRect(x: anchorX + typed + 1, y: lineRect.midY - 10, width: 1.5, height: 20).fill()

        CardShadow.draw(candidates.frame, radius: candidates.metrics.cornerRadius, dark: isDark)
        if settings.badge == .card {
            CardShadow.draw(badge.frame, radius: badge.metrics.cardRadius, dark: isDark)
        }
        NSGraphicsContext.restoreGraphicsState()

        surfaces.rule.color().setStroke()
        let edge = NSBezierPath(roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: 9.5, yRadius: 9.5)
        edge.lineWidth = 1
        edge.stroke()
    }
}
