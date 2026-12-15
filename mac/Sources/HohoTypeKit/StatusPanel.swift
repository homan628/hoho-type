import AppKit

/// The badge's two parts: the way of typing ("中", "速", "英"…) and the punctuation width ("半", "全", "自").
public enum BadgeTextRole {
    case mode
    case punctuation
}

/// Sizes of the two badge styles.
public struct BadgeMetrics: Equatable {
    // Dark tooltip.
    public var tagPadding = CGSize(width: 9, height: 5)
    public var tagGap: CGFloat = 6
    /// Line height 1.2 of the 15pt text.
    public var tagLineHeight: CGFloat = 18
    public var tagRadius: CGFloat = 6
    // The card: the candidate window's card with the mode in a square.
    public var cardPaddingLeading: CGFloat = 4
    public var cardPaddingTrailing: CGFloat = 8
    public var cardPaddingVertical: CGFloat = 4
    public var cardSquare: CGFloat = 26
    public var cardSquareRadius: CGFloat = 6
    public var cardGap: CGFloat = 8
    public var cardRadius: CGFloat = 8

    public init() {}
}

/// Draws the status badge: the mode and the punctuation width, as a dark tag
/// or as a card with the mode in a square of the wash.
public final class StatusView: NSView {
    public private(set) var state = TypingState(mode: .mixed, punctuation: .half)
    public var metrics = BadgeMetrics()
    public var settings = AppearanceSettings() {
        didSet {
            appearance = settings.colorMode.appearance
            update(state)
        }
    }

    public override var isFlipped: Bool { true }
    public override var isOpaque: Bool { false }

    var style: BadgeStyle { settings.badge == .card ? .card : .tag }

    public static func font(for role: BadgeTextRole, style: BadgeStyle, text: String) -> NSFont {
        switch (role, style) {
        case (.mode, _): return HohoFonts.text(text, size: 15, medium: true)
        case (.punctuation, .card): return HohoFonts.text(text, size: 14)
        case (.punctuation, _): return HohoFonts.text(text, size: 15)
        }
    }

    public static func measure(_ string: String, role: BadgeTextRole, style: BadgeStyle) -> CGSize {
        TextLine(string, font: font(for: role, style: style, text: string)).size
    }

    public static func size(
        of state: TypingState, style: BadgeStyle, metrics: BadgeMetrics = BadgeMetrics(),
        measure: (String, BadgeTextRole) -> CGSize
    ) -> CGSize {
        let mode = measure(state.modeMark, .mode)
        let punctuation = measure(state.punctuationMark, .punctuation)
        switch style {
        case .card:
            return CGSize(
                width: metrics.cardPaddingLeading + metrics.cardSquare + metrics.cardGap
                    + ceil(punctuation.width) + metrics.cardPaddingTrailing,
                height: metrics.cardSquare + 2 * metrics.cardPaddingVertical)
        case .tag, .hidden:
            return CGSize(
                width: 2 * metrics.tagPadding.width + ceil(mode.width) + metrics.tagGap
                    + ceil(punctuation.width),
                height: metrics.tagLineHeight + 2 * metrics.tagPadding.height)
        }
    }

    /// Sets the state and returns the size the view needs.
    @discardableResult
    public func update(_ state: TypingState) -> CGSize {
        self.state = state
        let style = self.style
        let size = Self.size(of: state, style: style, metrics: metrics) {
            Self.measure($0, role: $1, style: style)
        }
        setFrameSize(size)
        needsDisplay = true
        return size
    }

    var isDark: Bool {
        effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
    }

    public override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        needsDisplay = true
    }

    public override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        var systemAccent = ColorPreset.blue.base
        effectiveAppearance.performAsCurrentDrawingAppearance { systemAccent = SystemAccent.current() }
        let palette = CandidatePalette(settings: settings, dark: isDark, systemAccent: systemAccent)
        let surfaces = palette.surfaces
        let mode = state.modeMark
        let punctuation = state.punctuationMark
        let style = self.style
        let modeLine = { (color: RGB) in
            TextLine(mode, font: Self.font(for: .mode, style: style, text: mode), color: color.color())
        }
        let punctuationLine = { (color: RGB) in
            TextLine(
                punctuation, font: Self.font(for: .punctuation, style: style, text: punctuation),
                color: color.color())
        }

        switch style {
        case .card:
            NSBezierPath(roundedRect: bounds, xRadius: metrics.cardRadius, yRadius: metrics.cardRadius)
                .setFilling(surfaces.surface.color())
            let ring = NSBezierPath(
                roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: metrics.cardRadius - 0.5,
                yRadius: metrics.cardRadius - 0.5)
            surfaces.ring.setStroke()
            ring.lineWidth = 1
            ring.stroke()
            let square = CGRect(
                x: metrics.cardPaddingLeading, y: metrics.cardPaddingVertical, width: metrics.cardSquare,
                height: metrics.cardSquare)
            NSBezierPath(
                roundedRect: square, xRadius: metrics.cardSquareRadius, yRadius: metrics.cardSquareRadius
            ).setFilling(palette.accent.wash.color())
            modeLine(palette.accent.accentInk).draw(in: square, alignment: .center, context: context)
            let text = CGRect(
                x: square.maxX + metrics.cardGap, y: 0,
                width: bounds.width - square.maxX - metrics.cardGap - metrics.cardPaddingTrailing,
                height: bounds.height)
            punctuationLine(surfaces.ink3).draw(in: text, context: context)
        case .tag, .hidden:
            NSBezierPath(roundedRect: bounds, xRadius: metrics.tagRadius, yRadius: metrics.tagRadius)
                .setFilling(surfaces.tipBackground.color())
            let line = bounds.insetBy(dx: metrics.tagPadding.width, dy: metrics.tagPadding.height)
            let first = modeLine(surfaces.tipInk)
            let second = punctuationLine(surfaces.tipKey)
            // Both parts on one baseline, the pair centred on the line, as CSS aligns them.
            let ascent = max(first.ascent, second.ascent)
            let descent = max(first.descent, second.descent)
            let baseline = line.midY + (ascent - descent) / 2
            first.draw(baseline: baseline, x: line.minX, context: context)
            second.draw(baseline: baseline, x: line.minX + ceil(first.width) + metrics.tagGap, context: context)
        }
    }
}

private extension NSBezierPath {
    func setFilling(_ color: NSColor) {
        color.setFill()
        fill()
    }
}

/// The status badge's window: like the candidate window it never takes focus,
/// shows on every Space and over full-screen apps, and lets clicks through.
/// Fades out on its own. One for the whole process.
public final class StatusPanel: StatusDisplay {
    private(set) var panel: NSPanel?
    let view = StatusView()
    private var caret: NSRect?
    private var cancelFade: (() -> Void)?
    /// Counts shows, so a fade that finishes after a newer show leaves it alone.
    private var generation = 0

    /// Seconds the badge stays before it fades.
    public static let visibleTime: TimeInterval = 1.2
    public static let fadeTime: TimeInterval = 0.25

    /// The candidate window's frame on screen while it is shown.
    public var candidateFrame: () -> NSRect? = { nil }

    public init(appearance: AppearanceModel? = nil) {
        if let appearance {
            view.settings = appearance.settings
            appearance.observe { [weak self] settings in self?.apply(settings) }
        }
        NotificationCenter.default.addObserver(
            forName: NSColor.systemColorsDidChangeNotification, object: nil, queue: .main
        ) { [weak self] _ in
            self?.view.needsDisplay = true
        }
    }

    /// New settings show at once on a badge still on screen; "no badge" hides it.
    func apply(_ settings: AppearanceSettings) {
        view.settings = settings
        guard let panel, panel.isVisible else { return }
        if settings.badge == .hidden {
            hide()
            return
        }
        panel.hasShadow = settings.badge == .card
        place(panel, size: view.frame.size)
        panel.invalidateShadow()
    }

    private func makePanel() -> NSPanel {
        let panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 40, height: 24),
            styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        panel.hidesOnDeactivate = false
        panel.becomesKeyOnlyIfNeeded = true
        panel.ignoresMouseEvents = true
        panel.level = NSWindow.Level(rawValue: Int(CGShieldingWindowLevel()) - 1)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.isReleasedWhenClosed = false
        panel.animationBehavior = .none
        panel.contentView = view
        return panel
    }

    public func show(_ state: TypingState, near caret: NSRect?) {
        guard view.settings.badge != .hidden else {
            hide()
            return
        }
        let panel = self.panel ?? makePanel()
        self.panel = panel
        generation += 1
        cancelFade?()

        // Only the card has a window shadow.
        panel.hasShadow = view.settings.badge == .card
        let size = view.update(state)
        self.caret = caret
        place(panel, size: size)
        panel.alphaValue = 1
        panel.invalidateShadow()
        panel.orderFrontRegardless()

        let shown = generation
        cancelFade = mainQueueScheduler(Self.visibleTime) { [weak self] in
            self?.fade(shown)
        }
    }

    /// The candidate window moved or appeared: keep clear of it.
    public func candidatesChanged() {
        guard let panel, panel.isVisible else { return }
        place(panel, size: view.frame.size)
    }

    private func place(_ panel: NSPanel, size: CGSize) {
        let screens = NSScreen.screens
        var screen = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let anchor = caret ?? NSRect(origin: NSEvent.mouseLocation, size: .zero)
        if let index = PanelPlacement.screenIndex(for: anchor, frames: screens.map(\.frame)) {
            screen = screens[index].visibleFrame
        }
        let origin = StatusPlacement.origin(
            caret: caret, badge: size, screen: screen, candidates: candidateFrame())
        panel.setFrame(NSRect(origin: origin, size: size), display: true)
    }

    private func fade(_ shown: Int) {
        guard let panel, shown == generation else { return }
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = Self.fadeTime
            panel.animator().alphaValue = 0
        }, completionHandler: { [weak self] in
            guard let self, shown == self.generation else { return }
            self.panel?.orderOut(nil)
        })
    }

    public func hide() {
        generation += 1
        cancelFade?()
        cancelFade = nil
        panel?.orderOut(nil)
    }
}
