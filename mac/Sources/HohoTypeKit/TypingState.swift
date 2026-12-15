import AppKit

/// What the status badge next to the caret shows: the way of typing and the
/// width of punctuation, from the engine's answer.
public struct TypingState: Equatable {
    public var mode: EngineReply.Mode
    public var punctuation: EngineReply.Punctuation
    public var autoPunctuation: Bool
    /// The one reading mixed typing uses; always nil in English.
    public var only: EngineReply.Only?

    public init(
        mode: EngineReply.Mode, punctuation: EngineReply.Punctuation, only: EngineReply.Only? = nil,
        autoPunctuation: Bool = false
    ) {
        self.mode = mode
        self.punctuation = punctuation
        self.autoPunctuation = mode == .mixed && autoPunctuation
        self.only = mode == .mixed ? only : nil
    }

    /// The same characters whatever the system's language. English is
    /// typing straight to the app (英).
    public static func modeMark(_ mode: EngineReply.Mode, only: EngineReply.Only? = nil) -> String {
        switch mode {
        case .english: return "英"
        case .mixed:
            switch only {
            case nil: return "中"
            case .quick: return "速"
            case .cangjie: return "倉"
            case .jyutping: return "粵"
            case .pinyin: return "拼"
            }
        }
    }

    public var modeMark: String { Self.modeMark(mode, only: only) }

    public static func punctuationMark(_ punctuation: EngineReply.Punctuation) -> String {
        switch punctuation {
        case .half: return "半"
        case .full: return "全"
        }
    }

    public var punctuationMark: String { autoPunctuation ? "自" : Self.punctuationMark(punctuation) }

    /// "中 全", "英 半", "速 半", "中 自".
    public var label: String { modeMark + " " + punctuationMark }

    // The menu tracks the current width. The badge tracks manual mode changes.
    func badgeChanged(from previous: TypingState?) -> Bool {
        guard let previous else { return false }
        return previous.mode != mode || previous.only != only
            || previous.autoPunctuation != autoPunctuation
            || (!autoPunctuation && previous.punctuation != punctuation)
    }
}

/// Shows the typing state briefly next to the caret.
public protocol StatusDisplay: AnyObject {
    /// `caret` is the screen rectangle to sit next to, nil if the app does not tell.
    func show(_ state: TypingState, near caret: NSRect?)
    func hide()
}

/// Where the status badge goes. Screen coordinates, origin at the bottom left.
public enum StatusPlacement {
    public static let gap: CGFloat = 4
    /// Distance from the screen's corner when the caret is unknown.
    public static let cornerMargin: CGFloat = 24

    /// Above the caret's line, left edges aligned: the text being typed is on
    /// the line and the candidate window normally below it. Below the line
    /// when the candidate window is above it or there is no room above.
    /// Beside the candidate window when it would still cover it. Without a
    /// caret: the bottom left corner of `screen` (the pointer's screen).
    public static func origin(caret: CGRect?, badge: CGSize, screen: CGRect, candidates: CGRect?)
        -> CGPoint {
        var point: CGPoint
        if let caret {
            let above = CGPoint(x: caret.minX, y: caret.maxY + gap)
            let below = CGPoint(x: caret.minX, y: caret.minY - gap - badge.height)
            let candidatesAbove = candidates.map { $0.minY >= caret.midY } ?? false
            if candidatesAbove {
                point = below
            } else if above.y + badge.height <= screen.maxY {
                point = above
            } else {
                point = below
            }
        } else {
            point = CGPoint(x: screen.minX + cornerMargin, y: screen.minY + cornerMargin)
        }
        point = clamp(point, badge: badge, screen: screen)

        if let candidates, CGRect(origin: point, size: badge).intersects(candidates) {
            // Beside the candidate window, level with its edge nearest the caret.
            let y = point.y > candidates.midY ? candidates.maxY - badge.height : candidates.minY
            point = CGPoint(x: candidates.maxX + gap, y: y)
            if point.x + badge.width > screen.maxX {
                point.x = candidates.minX - gap - badge.width
            }
            point = clamp(point, badge: badge, screen: screen)
        }
        return CGPoint(x: point.x.rounded(), y: point.y.rounded())
    }

    private static func clamp(_ point: CGPoint, badge: CGSize, screen: CGRect) -> CGPoint {
        CGPoint(
            x: min(max(point.x, screen.minX), screen.maxX - badge.width),
            y: min(max(point.y, screen.minY), screen.maxY - badge.height))
    }
}
