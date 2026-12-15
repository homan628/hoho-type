import AppKit

/// The engine counts in Unicode scalars; AppKit counts in UTF-16 units.
public enum ScalarMath {
    /// UTF-16 length of the first `count` scalars of `text`.
    public static func utf16Offset(ofScalar count: Int, in text: String) -> Int {
        var offset = 0
        for scalar in text.unicodeScalars.prefix(max(count, 0)) {
            offset += scalar.utf16.count
        }
        return offset
    }

    /// The last `count` scalars of `text` (all of it if shorter).
    public static func suffix(_ text: String, scalars count: Int) -> String {
        String(String.UnicodeScalarView(text.unicodeScalars.suffix(max(count, 0))))
    }

    public static func droppingLast(_ text: String, scalars count: Int) -> String {
        String(String.UnicodeScalarView(text.unicodeScalars.dropLast(max(count, 0))))
    }
}

/// The text being typed, as the app draws it: underlined, with a thicker
/// underline under the focused segment.
public enum PreeditText {
    public static func attributedString(for preedit: EngineReply.Preedit) -> NSAttributedString {
        let string = NSMutableAttributedString(string: preedit.text)
        let whole = NSRange(location: 0, length: string.length)
        string.addAttribute(.underlineStyle, value: NSUnderlineStyle.single.rawValue, range: whole)
        string.addAttribute(.markedClauseSegment, value: 0, range: whole)

        for (index, segment) in preedit.segments.enumerated() {
            let start = ScalarMath.utf16Offset(ofScalar: segment.start, in: preedit.text)
            let end = ScalarMath.utf16Offset(ofScalar: segment.start + segment.length, in: preedit.text)
            guard end > start, end <= string.length else { continue }
            let range = NSRange(location: start, length: end - start)
            string.addAttribute(.markedClauseSegment, value: index, range: range)
            if segment.focused {
                string.addAttribute(
                    .underlineStyle, value: NSUnderlineStyle.thick.rawValue, range: range)
            }
        }
        return string
    }

    /// Where the app puts its caret inside the text being typed (UTF-16).
    public static func selectionRange(for preedit: EngineReply.Preedit) -> NSRange {
        NSRange(location: ScalarMath.utf16Offset(ofScalar: preedit.caret, in: preedit.text), length: 0)
    }

    /// The candidate window and the status badge line up with the focused
    /// segment, or the start, skipping spaces: after an English word the engine
    /// starts the text being typed with a space (" ", then " hel"), and the
    /// windows go by the first letter. Text of spaces only: just after them,
    /// where the next letter will be.
    public static func anchorIndex(for preedit: EngineReply.Preedit) -> Int {
        let start = preedit.segments.first(where: { $0.focused })?.start ?? 0
        let scalars = Array(preedit.text.unicodeScalars)
        var index = min(max(start, 0), scalars.count)
        while index < scalars.count, scalars[index] == " " { index += 1 }
        return ScalarMath.utf16Offset(ofScalar: index, in: preedit.text)
    }
}
