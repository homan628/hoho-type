import AppKit

/// The kinds of text in the candidate window.
public enum CandidateTextRole: CaseIterable {
    /// The number before a candidate.
    case label
    case text
    /// The highlighted candidate, set a little heavier.
    case selectedText
    /// The grey reading after a candidate (粵拼, 日文 …).
    case note
    /// The page, "1 / 3".
    case page
    /// The letters being typed, at the bottom left.
    case input
}

/// Sizes of the candidate window. Plain numbers so the layout can be tested
/// without fonts.
public struct CandidateMetrics: Equatable {
    /// The card's padding: space between its edge and the rows.
    public var inset: CGFloat = 6
    public var cornerRadius: CGFloat = 12
    /// The highlighted row's corner, concentric with the card's.
    public var highlightRadius: CGFloat = 6
    public var minimumWidth: CGFloat = 96
    /// The number's box; wider numbers widen it.
    public var labelWidth: CGFloat = 10

    // One candidate per row.
    public var rowHeight: CGFloat = 32
    public var rowPaddingLeading: CGFloat = 8
    public var rowPaddingTrailing: CGFloat = 10
    /// Between the number and the candidate.
    public var labelGap: CGFloat = 9
    /// The least space between the candidate and its note; notes line up at the right.
    public var noteGap: CGFloat = 18
    /// Extra separation between a shape code and a source in vertical lists.
    public var codeGap: CGFloat = 12
    public var pinSize: CGFloat = 11
    public var pinGap: CGFloat = 3
    /// Longer candidates are cut with an ellipsis.
    public var maximumTextWidth: CGFloat = 420
    /// Between the last row and the rule above the bottom line.
    public var footerGap: CGFloat = 4
    /// The rule, the space under it and the bottom line.
    public var footerHeight: CGFloat = 26
    public var footerRuleSpace: CGFloat = 4
    /// Left and right of the bottom line.
    public var footerPadding: CGFloat = 8
    /// Between the letters and the page when both are on the bottom line.
    public var footerItemGap: CGFloat = 12

    // Horizontal candidates wrap to fit the active screen.
    public var lineMaximumWidth: CGFloat = .infinity
    public var lineRowHeight: CGFloat = 36
    public var lineRowPaddingLeading: CGFloat = 7
    public var lineRowPaddingTrailing: CGFloat = 9
    /// Between number, candidate and note.
    public var lineGap: CGFloat = 6
    /// Between two candidates.
    public var lineItemGap: CGFloat = 2
    /// Before the rule that comes before the page.
    public var linePageMargin: CGFloat = 8
    /// Between that rule and the page.
    public var linePagePadding: CGFloat = 10
    /// After the page.
    public var linePageTrailing: CGFloat = 6
    public var lineRuleHeight: CGFloat = 22
    public var lineMaximumTextWidth: CGFloat = 240

    public init() {}
}

/// Where everything in the candidate window goes. Coordinates have the origin
/// at the top left.
public struct CandidateLayout: Equatable {
    public struct Row: Equatable {
        /// The whole row: the highlight and the clickable area.
        public var frame: CGRect
        public var label: CGRect
        public var text: CGRect
        public var codeHint: CGRect?
        public var note: CGRect?
        public var pin: CGRect?
    }

    public var arrangement: CandidateArrangement
    public var size: CGSize
    public var rows: [Row]
    /// The page indicator, present when there is more than one page.
    public var footer: CGRect?
    /// The mode mark's square, present when the list has one.
    public var input: CGRect?
    /// The 1px rule above the bottom line (vertical) or before the page (horizontal).
    public var rule: CGRect?

    public init(
        arrangement: CandidateArrangement = .vertical, size: CGSize, rows: [Row], footer: CGRect?,
        input: CGRect? = nil, rule: CGRect? = nil
    ) {
        self.arrangement = arrangement
        self.size = size
        self.rows = rows
        self.footer = footer
        self.input = input
        self.rule = rule
    }

    /// Compact labels reserve the same space as full labels so moving the
    /// highlight never shifts later candidates or changes their hit areas.
    private struct SourceLabel {
        var textSize: CGSize = .zero
        var visible = false
        var pinSize: CGFloat = 0
        var gap: CGFloat = 0

        var width: CGFloat { pinSize + gap + ceil(textSize.width) }

        func pin(x: CGFloat, midY: CGFloat) -> CGRect? {
            guard pinSize > 0 else { return nil }
            return CGRect(x: x, y: (midY - pinSize / 2).rounded(), width: pinSize, height: pinSize)
        }

        func note(x: CGFloat, midY: CGFloat, limit: CGFloat) -> CGRect? {
            guard visible else { return nil }
            return centred(textSize, x: x + pinSize + gap, width: ceil(textSize.width),
                           midY: midY, limit: limit)
        }
    }

    public static func compute(
        list: CandidateList, arrangement: CandidateArrangement = .vertical,
        sourceLabels: CandidateSourceLabels = .full,
        metrics: CandidateMetrics = CandidateMetrics(),
        measure: (String, CandidateTextRole) -> CGSize
    ) -> CandidateLayout {
        let notes = list.items.enumerated().map { index, item -> SourceLabel in
            guard sourceLabels != .off else { return SourceLabel() }
            let show = sourceLabels == .full || index == 0 || index == list.highlighted
                || item.pinned || list.items[index - 1].note != item.note
            return SourceLabel(
                textSize: item.note.isEmpty ? .zero : measure(item.note, .note),
                visible: show && !item.note.isEmpty,
                pinSize: item.pinned ? metrics.pinSize : 0,
                gap: item.pinned && !item.note.isEmpty ? metrics.pinGap : 0)
        }
        switch arrangement {
        case .vertical: return vertical(list: list, notes: notes, metrics: metrics, measure: measure)
        case .horizontal: return horizontal(list: list, notes: notes, metrics: metrics, measure: measure)
        }
    }

    private static func textRole(_ list: CandidateList, _ index: Int) -> CandidateTextRole {
        index == list.highlighted ? .selectedText : .text
    }

    /// A box of `size` centred on the line through `midY`.
    private static func centred(_ size: CGSize, x: CGFloat, width: CGFloat, midY: CGFloat, limit: CGFloat)
        -> CGRect {
        let height = min(ceil(size.height), limit)
        return CGRect(x: x, y: (midY - height / 2).rounded(), width: width, height: height)
    }

    /// One candidate per row: number, candidate, and the notes in a column at
    /// the right; the page and the mode mark on a line under a rule.
    private static func vertical(
        list: CandidateList, notes: [SourceLabel], metrics: CandidateMetrics,
        measure: (String, CandidateTextRole) -> CGSize
    ) -> CandidateLayout {
        let labelSizes = list.items.map { measure($0.label, .label) }
        let textSizes = list.items.indices.map { measure(list.items[$0].text, textRole(list, $0)) }

        let labelWidth = max(metrics.labelWidth, ceil(labelSizes.map(\.width).max() ?? 0))
        let textWidth = min(ceil(textSizes.map(\.width).max() ?? 0), metrics.maximumTextWidth)
        let hintSizes = list.items.map { item in item.codeHint.map { measure($0, .note) } ?? .zero }
        let hintWidth = ceil(hintSizes.map(\.width).max() ?? 0)
        let noteWidth = notes.map(\.width).max() ?? 0

        var rowWidth = metrics.rowPaddingLeading + labelWidth + metrics.labelGap + textWidth
            + metrics.rowPaddingTrailing
        if hintWidth > 0 { rowWidth += metrics.noteGap + hintWidth }
        if noteWidth > 0 { rowWidth += (hintWidth > 0 ? metrics.codeGap : metrics.noteGap) + noteWidth }

        let showsPages = list.pageCount > 1
        let showsFooter = showsPages || list.input != nil
        let pageSize = showsPages
            ? measure(pageText(page: list.page, pageCount: list.pageCount), .page) : .zero
        let inputSize = list.input.map { measure($0, .input) } ?? .zero
        let inputWidth = min(ceil(inputSize.width), metrics.maximumTextWidth)
        var footerWidth = 2 * metrics.footerPadding + ceil(pageSize.width)
        if list.input != nil {
            footerWidth += inputWidth + (showsPages ? metrics.footerItemGap : 0)
        }
        rowWidth = max(rowWidth, metrics.minimumWidth - 2 * metrics.inset, showsFooter ? footerWidth : 0)

        let labelX = metrics.inset + metrics.rowPaddingLeading
        let textX = labelX + labelWidth + metrics.labelGap
        let noteRight = metrics.inset + rowWidth - metrics.rowPaddingTrailing
        let hintX = noteRight - noteWidth - (noteWidth > 0 ? metrics.codeGap : 0) - hintWidth

        var rows: [Row] = []
        var y = metrics.inset
        for index in list.items.indices {
            let midY = y + metrics.rowHeight / 2
            let note = notes[index]
            let noteX = noteRight - note.width
            rows.append(Row(
                frame: CGRect(x: metrics.inset, y: y, width: rowWidth, height: metrics.rowHeight),
                label: centred(
                    labelSizes[index], x: labelX, width: labelWidth, midY: midY, limit: metrics.rowHeight),
                text: centred(
                    textSizes[index], x: textX, width: min(ceil(textSizes[index].width), textWidth),
                    midY: midY, limit: metrics.rowHeight),
                codeHint: list.items[index].codeHint == nil ? nil : centred(
                    hintSizes[index], x: hintX, width: ceil(hintSizes[index].width),
                    midY: midY, limit: metrics.rowHeight),
                note: note.note(x: noteX, midY: midY, limit: metrics.rowHeight),
                pin: note.pin(x: noteX, midY: midY)
            ))
            y += metrics.rowHeight
        }

        var footer: CGRect?
        var letters: CGRect?
        var rule: CGRect?
        if showsFooter {
            let ruleY = y + metrics.footerGap
            rule = CGRect(x: metrics.inset, y: ruleY, width: rowWidth, height: 1)
            let lineTop = ruleY + 1 + metrics.footerRuleSpace
            let lineHeight = metrics.footerHeight - 1 - metrics.footerRuleSpace
            let midY = lineTop + lineHeight / 2
            if showsPages {
                let width = ceil(pageSize.width)
                footer = centred(
                    pageSize, x: metrics.inset + rowWidth - metrics.footerPadding - width, width: width,
                    midY: midY, limit: lineHeight)
            }
            if list.input != nil {
                letters = centred(
                    inputSize, x: metrics.inset + metrics.footerPadding, width: inputWidth, midY: midY,
                    limit: lineHeight)
            }
            y = ruleY + metrics.footerHeight
        }

        return CandidateLayout(
            arrangement: .vertical,
            size: CGSize(width: rowWidth + 2 * metrics.inset, height: y + metrics.inset),
            rows: rows, footer: footer, input: letters, rule: rule)
    }

    /// Keep each horizontal candidate together with its codes and source. Reserve
    /// space for the input and page on the same line as the last candidate.
    private static func horizontal(
        list: CandidateList, notes: [SourceLabel], metrics: CandidateMetrics,
        measure: (String, CandidateTextRole) -> CGSize
    ) -> CandidateLayout {
        let height = metrics.lineRowHeight
        let showsPages = list.pageCount > 1
        let showsFooter = showsPages || list.input != nil
        let pageSize = showsPages
            ? measure(pageText(page: list.page, pageCount: list.pageCount), .page) : .zero
        let inputSize = list.input.map { measure($0, .input) } ?? .zero
        let inputWidth = min(ceil(inputSize.width), metrics.lineMaximumTextWidth)
        let itemGap = showsPages && list.input != nil ? metrics.footerItemGap : 0
        let ruleOffset = metrics.lineItemGap + metrics.linePageMargin
        let footerWidth = showsFooter ? ruleOffset + 1 + metrics.linePagePadding + inputWidth
            + itemGap + ceil(pageSize.width) + metrics.linePageTrailing : 0

        var rows: [Row] = []
        var x = metrics.inset
        var y = metrics.inset
        var right: CGFloat = 0
        for (index, item) in list.items.enumerated() {
            let labelSize = measure(item.label, .label)
            let textSize = measure(item.text, textRole(list, index))
            let labelWidth = max(metrics.labelWidth, ceil(labelSize.width))
            let textWidth = min(ceil(textSize.width), metrics.lineMaximumTextWidth)
            let note = notes[index]
            let hintSize = item.codeHint.map { measure($0, .note) }
            let hintWidth = hintSize.map { metrics.lineGap + ceil($0.width) } ?? 0
            let noteGap = note.width > 0 ? metrics.lineGap : 0
            let width = metrics.lineRowPaddingLeading + labelWidth + metrics.lineGap + textWidth
                + hintWidth + noteGap + note.width + metrics.lineRowPaddingTrailing
            let trailing = index == list.items.count - 1 ? footerWidth : 0
            if x > metrics.inset && x + width + trailing + metrics.inset > metrics.lineMaximumWidth {
                x = metrics.inset
                y += height
            }
            let midY = y + height / 2
            let labelX = x + metrics.lineRowPaddingLeading
            let textX = labelX + labelWidth + metrics.lineGap
            let noteX = textX + textWidth + hintWidth + noteGap
            rows.append(Row(
                frame: CGRect(x: x, y: y, width: width, height: height),
                label: centred(labelSize, x: labelX, width: labelWidth, midY: midY, limit: height),
                text: centred(textSize, x: textX, width: textWidth, midY: midY, limit: height),
                codeHint: hintSize.map {
                    centred($0, x: textX + textWidth + metrics.lineGap, width: ceil($0.width),
                            midY: midY, limit: height)
                },
                note: note.note(x: noteX, midY: midY, limit: height),
                pin: note.pin(x: noteX, midY: midY)))
            right = max(right, x + width)
            x += width + metrics.lineItemGap
        }
        if !rows.isEmpty { x -= metrics.lineItemGap }
        let panelWidth = max(right, x + footerWidth) + metrics.inset

        var footer: CGRect?
        var letters: CGRect?
        var rule: CGRect?
        if showsFooter {
            let midY = y + height / 2
            let ruleX = x + ruleOffset
            rule = CGRect(
                x: ruleX, y: (midY - metrics.lineRuleHeight / 2).rounded(), width: 1,
                height: metrics.lineRuleHeight)
            x = ruleX + 1 + metrics.linePagePadding
            if list.input != nil {
                letters = centred(inputSize, x: x, width: inputWidth, midY: midY, limit: height)
                x += inputWidth + itemGap
            }
            if showsPages {
                footer = centred(pageSize, x: x, width: ceil(pageSize.width), midY: midY, limit: height)
            }
        }

        return CandidateLayout(
            arrangement: .horizontal,
            size: CGSize(width: max(panelWidth, metrics.minimumWidth), height: y + height + metrics.inset),
            rows: rows, footer: footer, input: letters, rule: rule)
    }

    public static func pageText(page: Int, pageCount: Int) -> String {
        "\(page + 1) / \(pageCount)"
    }

    /// The row under a point, for clicks.
    public func rowIndex(at point: CGPoint) -> Int? {
        rows.firstIndex { $0.frame.contains(point) }
    }
}

/// Where the candidate window goes on the screen. Screen coordinates, origin
/// at the bottom left.
public enum PanelPlacement {
    public static let gap: CGFloat = 4

    /// Below the caret, left edges aligned; above it when there is no room
    /// below; moved left when it would pass the right edge.
    public static func origin(caret: CGRect, panel: CGSize, screen: CGRect) -> CGPoint {
        var x = caret.minX
        if x + panel.width > screen.maxX { x = screen.maxX - panel.width }
        if x < screen.minX { x = screen.minX }

        var y = caret.minY - gap - panel.height
        if y < screen.minY {
            y = caret.maxY + gap
            if y + panel.height > screen.maxY {
                // No room on either side: stay on the screen, on the roomier side.
                let below = caret.minY - screen.minY
                let above = screen.maxY - caret.maxY
                y = above >= below ? screen.maxY - panel.height : screen.minY
            }
        }
        return CGPoint(x: x.rounded(), y: y.rounded())
    }

    /// Index of the screen the caret is on, given every screen's frame.
    public static func screenIndex(for caret: CGRect, frames: [CGRect]) -> Int? {
        let point = CGPoint(x: caret.midX, y: caret.midY)
        if let hit = frames.firstIndex(where: { $0.insetBy(dx: -1, dy: -1).contains(point) }) {
            return hit
        }
        // A caret slightly off every screen: take the nearest one.
        func distance(_ screen: CGRect) -> CGFloat {
            let dx = max(screen.minX - point.x, 0, point.x - screen.maxX)
            let dy = max(screen.minY - point.y, 0, point.y - screen.maxY)
            return dx * dx + dy * dy
        }
        return frames.indices.min { distance(frames[$0]) < distance(frames[$1]) }
    }
}
