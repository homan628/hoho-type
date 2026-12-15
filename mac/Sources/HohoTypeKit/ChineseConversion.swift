import Foundation

/// An explicit edit of committed text. Both the text and the insertion
/// point must still match the snapshot when the replacement is made.
struct ChineseConversion {
    private let selection: NSRange
    private let range: NSRange
    private let before: String
    private let after: String

    private var outputRange: NSRange {
        NSRange(location: range.location, length: after.utf16.count)
    }

    private static func hasComposition(_ client: TextClient) -> Bool {
        let marked = client.markedRange()
        return marked.location != NSNotFound && marked.length != 0
    }

    static func prepare(
        in client: TextClient, previous: ChineseConversion?,
        convert: (String) -> String?
    ) -> ChineseConversion? {
        let selection = client.conversionSelection()
        let limit = 16_384
        guard selection.location >= 0, selection.location < Int(Int32.max),
              (0...limit).contains(selection.length), NSMaxRange(selection) < Int(Int32.max),
              !hasComposition(client) else { return nil }

        // A normal text system collapses the selection after insertion.
        // An immediate second press restores just the original span, even
        // when different Traditional spellings merged into one character.
        if let previous,
           selection == previous.outputRange ||
           (selection.length == 0 && selection.location == NSMaxRange(previous.outputRange)) {
            return ChineseConversion(selection: selection, range: previous.outputRange,
                                     before: previous.after, after: previous.before)
        }

        var range = selection
        if selection.length == 0 {
            let length = min(selection.location, limit)
            guard length > 0 else { return nil }
            range = NSRange(location: selection.location - length, length: length)
        }
        guard var text = client.string(in: range), text.utf16.count == range.length else { return nil }
        if selection.length == 0 {
            if let newline = text.lastIndex(where: \.isNewline) {
                text = String(text[text.index(after: newline)...])
                range = NSRange(location: selection.location - text.utf16.count, length: text.utf16.count)
            } else if range.location != 0 {
                // Cannot establish where this line begins. Never edit a suffix by accident.
                return nil
            }
        }
        guard !text.isEmpty, !text.contains("\u{fffc}"), !text.contains("\u{fffd}"),
              !text.utf8.contains(0), let replacement = convert(text),
              !replacement.isEmpty, replacement != text else { return nil }
        return ChineseConversion(selection: selection, range: range, before: text, after: replacement)
    }

    func apply(to client: TextClient) -> Bool {
        guard let current = client.string(in: range), current.utf16.elementsEqual(before.utf16),
              !Self.hasComposition(client), client.conversionSelection() == selection else { return false }
        client.insertText(after, replacementRange: range)
        return true
    }
}
