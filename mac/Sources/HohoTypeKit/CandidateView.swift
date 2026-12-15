import AppKit
import CoreText

/// One line of text drawn with Core Text, centred on a box the way CSS
/// centres a line box: the fonts' ascent and descent around the middle.
struct TextLine {
    let line: CTLine
    let attributes: [NSAttributedString.Key: Any]
    let width: CGFloat
    let ascent: CGFloat
    let descent: CGFloat

    init(_ string: String, font: NSFont, color: NSColor? = .black, kern: CGFloat = 0) {
        var attributes: [NSAttributedString.Key: Any] = [.font: font]
        if let color {
            attributes[NSAttributedString.Key(kCTForegroundColorAttributeName as String)] = color.cgColor
        } else {
            attributes[NSAttributedString.Key(kCTForegroundColorFromContextAttributeName as String)] = true
        }
        if kern != 0 { attributes[.kern] = kern }
        self.attributes = attributes
        line = CTLineCreateWithAttributedString(NSAttributedString(string: string, attributes: attributes))
        var ascent: CGFloat = 0
        var descent: CGFloat = 0
        var leading: CGFloat = 0
        width = CGFloat(CTLineGetTypographicBounds(line, &ascent, &descent, &leading))
        self.ascent = ascent
        self.descent = descent
    }

    var size: CGSize { CGSize(width: width, height: ascent + descent) }

    /// Draws in a flipped context, vertically centred on `rect`; cut with an
    /// ellipsis when wider than it.
    func draw(in rect: CGRect, alignment: NSTextAlignment = .left, context: CGContext, color: NSColor? = nil) {
        var drawn = line
        var drawnWidth = width
        if width > rect.width + 0.5 {
            let ellipsis = CTLineCreateWithAttributedString(
                NSAttributedString(string: "…", attributes: attributes))
            if let cut = CTLineCreateTruncatedLine(line, Double(rect.width), .end, ellipsis) {
                drawn = cut
                drawnWidth = CGFloat(CTLineGetTypographicBounds(cut, nil, nil, nil))
            }
        }
        var x = rect.minX
        if alignment == .right { x = rect.maxX - drawnWidth }
        if alignment == .center { x = rect.midX - drawnWidth / 2 }
        draw(drawn, baseline: rect.midY + (ascent - descent) / 2, x: x, context: context, color: color)
    }

    /// Draws in a flipped context with the baseline at `baseline`.
    func draw(baseline: CGFloat, x: CGFloat, context: CGContext) {
        draw(line, baseline: baseline, x: x, context: context)
    }

    private func draw(_ line: CTLine, baseline: CGFloat, x: CGFloat, context: CGContext, color: NSColor? = nil) {
        context.saveGState()
        if let color { context.setFillColor(color.cgColor) }
        context.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
        context.textPosition = CGPoint(x: x, y: baseline)
        CTLineDraw(line, context)
        context.restoreGState()
    }
}

/// Draws the candidate list as a menu card: one row per candidate (or
/// laid out horizontally) with its number, optional code and source; one row
/// highlighted with the wash or the solid colour; the page and the mode mark
/// on the bottom line.
public final class CandidateView: NSView, NSMenuDelegate {
    public private(set) var list = CandidateList(items: [])
    public private(set) var layout = CandidateLayout(size: .zero, rows: [], footer: nil)
    public var metrics = CandidateMetrics()
    /// How the window looks; changing it lays the list out again.
    public var settings = AppearanceSettings() {
        didSet {
            appearance = settings.colorMode.appearance
            update(list)
        }
    }
    /// Called with the row the user clicked.
    public var onChoose: ((Int) -> Void)?

    var onPreference: ((Int, PreferenceAction) -> Void)?
    var codesForText: ((String) -> [CandidateCode]?)?

    private var pressedRow: Int?
    private var menuGeneration = 0
    private var previousWindowLevel: NSWindow.Level?

    /// A menu can outlive the page or input field that opened it.
    func invalidateMenu() {
        resetTracking()
        currentLines.removeAll()
    }

    private func resetTracking() {
        menuGeneration &+= 1
        pressedRow = nil
    }

    private struct MenuAction {
        let generation: Int
        let row: Int
        let action: PreferenceAction
    }

    public override var isFlipped: Bool { true }
    public override var isOpaque: Bool { false }

    public static func font(
        for role: CandidateTextRole, text: String = "", arrangement: CandidateArrangement = .vertical
    ) -> NSFont {
        switch role {
        case .label:
            return HohoFonts.numbers(name: HohoFonts.barlowMedium, size: 13, fallbackWeight: .medium)
        case .text: return HohoFonts.text(text, size: 18)
        case .selectedText: return HohoFonts.text(text, size: 18, medium: true)
        case .note: return HohoFonts.text(text, size: arrangement == .horizontal ? 11 : 12)
        case .page:
            return HohoFonts.numbers(name: HohoFonts.condensedSemiBold, size: 14, fallbackWeight: .semibold)
        case .input:
            return HohoFonts.numbers(name: HohoFonts.condensedSemiBold, size: 14, fallbackWeight: .semibold)
        }
    }

    /// Letter spacing of the page and the letters, .02em.
    static func kern(for role: CandidateTextRole) -> CGFloat {
        role == .page || role == .input ? 14 * 0.02 : 0
    }

    static func line(
        _ string: String, role: CandidateTextRole, arrangement: CandidateArrangement, color: NSColor = .black
    ) -> TextLine {
        TextLine(
            string, font: font(for: role, text: string, arrangement: arrangement), color: color,
            kern: kern(for: role))
    }

    public static func measure(
        _ string: String, role: CandidateTextRole, arrangement: CandidateArrangement = .vertical
    ) -> CGSize {
        line(string, role: role, arrangement: arrangement).size
    }

    // These lines belong only to the current page, never to a history
    // of inputs. Their colour comes from the drawing context so a focus
    // or appearance change doesn't need another Core Text layout pass.
    private struct LineKey: Hashable {
        let text: String
        let role: CandidateTextRole

        // Canonically equivalent characters can have different glyphs.
        static func == (lhs: Self, rhs: Self) -> Bool {
            lhs.role == rhs.role && lhs.text.utf8.elementsEqual(rhs.text.utf8)
        }
    }
    private var currentLines: [LineKey: TextLine] = [:]

    /// Sets the list and returns the size the view needs.
    @discardableResult
    public func update(_ list: CandidateList) -> CGSize {
        resetTracking()
        self.list = list
        let arrangement = settings.arrangement
        var lines: [LineKey: TextLine] = [:]
        lines.reserveCapacity(list.items.count * 5 + 2)
        func measure(_ text: String, role: CandidateTextRole) -> CGSize {
            let key = LineKey(text: text, role: role)
            if let made = lines[key] { return made.size }
            let line: TextLine
            if let existing = currentLines[key], arrangement == layout.arrangement {
                line = existing
            } else {
                let font = Self.font(for: role, text: text, arrangement: arrangement)
                line = TextLine(text, font: font, color: nil, kern: Self.kern(for: role))
            }
            lines[key] = line
            return line.size
        }
        layout = CandidateLayout.compute(
            list: list, arrangement: arrangement, sourceLabels: settings.sourceLabels, metrics: metrics
        ) { text, role in
            // The heavier weight can be wider, particularly in Latin text.
            // Reserve enough room before the highlight moves to that row.
            if role == .text || role == .selectedText {
                let regular = measure(text, role: .text)
                let selected = measure(text, role: .selectedText)
                return CGSize(width: max(regular.width, selected.width), height: max(regular.height, selected.height))
            }
            return measure(text, role: role)
        }
        currentLines = lines
        setFrameSize(layout.size)
        needsDisplay = true
        return layout.size
    }

    /// Light or dark as this view is shown now.
    var isDark: Bool {
        effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
    }

    public var palette: CandidatePalette {
        var accent = ColorPreset.blue.base
        effectiveAppearance.performAsCurrentDrawingAppearance { accent = SystemAccent.current() }
        return CandidatePalette(settings: settings, dark: isDark, systemAccent: accent)
    }

    public override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        needsDisplay = true
    }

    private static let pinImage = NSImage(systemSymbolName: "pin.fill", accessibilityDescription: nil)

    public override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        let palette = self.palette
        let surfaces = palette.surfaces
        let accent = palette.accent

        let card = NSBezierPath(
            roundedRect: bounds, xRadius: metrics.cornerRadius, yRadius: metrics.cornerRadius)
        surfaces.surface.color().setFill()
        card.fill()
        let ring = NSBezierPath(
            roundedRect: bounds.insetBy(dx: 0.5, dy: 0.5), xRadius: metrics.cornerRadius - 0.5,
            yRadius: metrics.cornerRadius - 0.5)
        surfaces.ring.setStroke()
        ring.lineWidth = 1
        ring.stroke()

        func paint(_ text: String, role: CandidateTextRole, color: NSColor, in rect: CGRect,
                   alignment: NSTextAlignment = .left) {
            let line = currentLines[LineKey(text: text, role: role)]
                ?? Self.line(text, role: role, arrangement: layout.arrangement, color: color)
            line.draw(in: rect, alignment: alignment, context: context, color: color)
        }
        let solid = settings.highlight == .solid
        for (index, row) in layout.rows.enumerated() where index < list.items.count {
            let item = list.items[index]
            let highlighted = index == list.highlighted
            var labelColor = surfaces.ink3.color()
            var textColor = surfaces.ink.color()
            var noteColor = surfaces.ink3.color()
            if highlighted {
                (solid ? accent.solid : accent.wash).color().setFill()
                NSBezierPath(
                    roundedRect: row.frame, xRadius: metrics.highlightRadius,
                    yRadius: metrics.highlightRadius
                ).fill()
                if solid {
                    textColor = accent.onSolid.color()
                    labelColor = accent.onSolid.color(alpha: 0.78)
                    noteColor = labelColor
                } else {
                    textColor = accent.accentInk.color()
                    labelColor = accent.pick.color()
                    noteColor = textColor
                }
            }
            paint(item.label, role: .label, color: labelColor, in: row.label, alignment: .right)
            paint(item.text, role: highlighted ? .selectedText : .text, color: textColor, in: row.text)
            if let hint = item.codeHint, let rect = row.codeHint {
                paint(hint, role: .note, color: noteColor, in: rect)
            }
            if let pin = row.pin,
               let image = Self.pinImage?.withSymbolConfiguration(.init(paletteColors: [noteColor])) {
                let scale = min(pin.width / image.size.width, pin.height / image.size.height)
                let width = image.size.width * scale, height = image.size.height * scale
                let rect = CGRect(x: pin.midX - width / 2, y: pin.midY - height / 2, width: width, height: height)
                image.draw(in: rect, from: .zero, operation: .sourceOver, fraction: 1,
                           respectFlipped: true, hints: nil)
            }
            if let note = row.note {
                paint(item.note, role: .note, color: noteColor, in: note)
            }
        }

        if let rule = layout.rule {
            surfaces.rule.color().setFill()
            rule.fill()
        }
        if let footer = layout.footer {
            paint(CandidateLayout.pageText(page: list.page, pageCount: list.pageCount),
                  role: .page, color: surfaces.ink3.color(), in: footer)
        }
        if let rect = layout.input, let input = list.input {
            paint(input, role: .input, color: surfaces.ink.color(), in: rect)
        }
    }

    // MARK: Mouse

    public override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    public override func menu(for event: NSEvent) -> NSMenu? {
        pressedRow = nil
        let location = convert(event.locationInWindow, from: nil)
        guard let row = layout.rowIndex(at: location), list.items.indices.contains(row) else { return nil }
        let candidate = list.items[row]
        let menu = NSMenu()
        menu.delegate = self
        menu.autoenablesItems = false
        if candidate.canCustomize, onPreference != nil {
            let sources = candidate.sources.isEmpty ? candidate.note : candidate.sources.joined(separator: "、")
            let picks = candidate.pickCount.map {
                String(format: Strings.text("candidate.picks", "選用 %ld 次"), $0)
            }
            let details = [sources, picks].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
            if !details.isEmpty {
                menu.addItem(withTitle: details, action: nil, keyEquivalent: "").isEnabled = false
                menu.addItem(.separator())
            }
            func option(_ action: PreferenceAction) -> NSMenuItem {
                let item = NSMenuItem(
                    title: action.title, action: #selector(changePreference(_:)), keyEquivalent: "")
                item.target = self
                if candidate.preference == action.rawValue { item.state = .on }
                item.representedObject = MenuAction(generation: menuGeneration, row: row, action: action)
                return item
            }
            let pin = menu.addItem(withTitle: Strings.text("candidate.pin", "置頂"), action: nil, keyEquivalent: "")
            let choices = NSMenu(title: pin.title)
            choices.autoenablesItems = false
            choices.addItem(option(.always))
            choices.addItem(option(.chinese))
            pin.submenu = choices
            menu.addItem(option(.boost))
            menu.addItem(option(.lower))
            if candidate.preference != nil { menu.addItem(option(.reset)) }
            if candidate.preference != nil || (candidate.pickCount ?? 0) > 0 {
                menu.addItem(.separator())
                menu.addItem(option(.forget))
            }
        }
        if codesForText != nil, candidate.text.unicodeScalars.contains(where: { $0.properties.isIdeographic }) {
            if !menu.items.isEmpty { menu.addItem(.separator()) }
            let title = Strings.text("candidate.codes", "其他輸入碼")
            let item = menu.addItem(withTitle: title, action: nil, keyEquivalent: "")
            let codes = InputCodesMenu(title: title)
            codes.delegate = codes
            codes.autoenablesItems = false
            codes.lookup = { [weak self, menuGeneration] in
                guard let self, self.menuGeneration == menuGeneration else { return nil }
                return self.codesForText?(candidate.base ?? candidate.text)
            }
            item.submenu = codes
        }
        return menu.items.isEmpty ? nil : menu
    }

    // The candidate panel normally floats above every menu, even its own.
    public func menuWillOpen(_ menu: NSMenu) {
        guard let window, window.level.rawValue >= NSWindow.Level.popUpMenu.rawValue else { return }
        previousWindowLevel = window.level
        window.level = NSWindow.Level(rawValue: NSWindow.Level.popUpMenu.rawValue - 1)
    }

    public func menuDidClose(_ menu: NSMenu) {
        if let level = previousWindowLevel { window?.level = level }
        previousWindowLevel = nil
    }

    @objc private func changePreference(_ item: NSMenuItem) {
        guard let change = item.representedObject as? MenuAction, change.generation == menuGeneration else { return }
        onPreference?(change.row, change.action)
    }

    public override func mouseDown(with event: NSEvent) {
        if event.modifierFlags.contains(.control) {
            pressedRow = nil
            if let menu = menu(for: event) {
                NSMenu.popUpContextMenu(menu, with: event, for: self)
            }
            return
        }
        pressedRow = layout.rowIndex(at: convert(event.locationInWindow, from: nil))
    }

    public override func mouseUp(with event: NSEvent) {
        let row = layout.rowIndex(at: convert(event.locationInWindow, from: nil))
        defer { pressedRow = nil }
        if let row, row == pressedRow {
            onChoose?(row)
        }
    }
}

/// Only look up the candidate when the user opens this submenu. Reopening
/// it within the same context menu reuses the already loaded rows.
private final class InputCodesMenu: NSMenu, NSMenuDelegate {
    var lookup: (() -> [CandidateCode]?)?

    func menuNeedsUpdate(_ menu: NSMenu) {
        guard let lookup else { return }
        self.lookup = nil
        var titles = (lookup() ?? []).map { LanguageSettingsView.readingName($0.reading) + "  " + $0.key }
        if titles.isEmpty { titles = [Strings.text("candidate.codes.none", "沒有其他輸入碼")] }
        for title in titles {
            addItem(withTitle: title, action: nil, keyEquivalent: "").isEnabled = false
        }
    }
}
