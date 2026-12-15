import AppKit
import HohoObjCSupport
import InputMethodKit

/// The part of the app's text field the shell uses. The real one wraps the
/// IMKTextInput proxy; tests use a text buffer.
public protocol TextClient: AnyObject {
    /// The host text system announces input source switches at the caret.
    var showsInputSourceIndicator: Bool { get }
    /// `location` is NSNotFound when the app does not tell where the caret is.
    func selectedRange() -> NSRange
    /// Leave an invalid length detectable before editing a selection.
    func conversionSelection() -> NSRange
    func markedRange() -> NSRange
    /// The document's text in a UTF-16 range, or nil when the app does not give it.
    func string(in range: NSRange) -> String?
    func insertText(_ text: String, replacementRange: NSRange)
    func setMarkedText(_ text: NSAttributedString, selectionRange: NSRange, replacementRange: NSRange)
    /// Screen rectangle of the character at `index` (UTF-16) of the text being typed.
    func caretRect(markedIndex index: Int) -> NSRect?
    /// Asks the system to make another entry of hoho type the current one.
    func selectInputMode(_ identifier: String)
}

public extension TextClient {
    func conversionSelection() -> NSRange { selectedRange() }

    var showsInputSourceIndicator: Bool {
        if #available(macOS 14, *) { return true }
        return false
    }
}

public let notFoundRange = NSRange(location: NSNotFound, length: NSNotFound)

/// The text just before the caret, read from the app.
public struct CaretContext: Equatable {
    /// UTF-16 offset of the caret in the document (the start of the text being typed, if any).
    public var location: Int
    /// Up to `readLength` UTF-16 units before the caret.
    public var before: String

    static let readLength = 160

    /// The last 64 Unicode scalars, as the engine wants them.
    public var engineText: String {
        let scalars = before.unicodeScalars
        guard scalars.count > 64 else { return before }
        return String(String.UnicodeScalarView(scalars.suffix(64)))
    }

    /// - Parameters:
    ///   - markedCaretOffset: when text is being typed, the caret's UTF-16 offset
    ///     inside it (as the shell last set it); nil when nothing is being typed.
    ///   - afterOwnCommit: the shell has just inserted text, so a caret at 0 can
    ///     only mean the app does not really report its caret.
    public static func read(from client: TextClient, markedCaretOffset: Int?, afterOwnCommit: Bool)
        -> CaretContext? {
        var implausible = false
        return read(
            from: client, markedCaretOffset: markedCaretOffset, afterOwnCommit: afterOwnCommit,
            implausible: &implausible)
    }

    /// `implausible` is set when the app answered a caret at 0 right after the
    /// shell inserted text: it answers, but not with its real caret.
    public static func read(
        from client: TextClient, markedCaretOffset: Int?, afterOwnCommit: Bool,
        implausible: inout Bool
    ) -> CaretContext? {
        let selection = client.selectedRange()
        guard selection.location != NSNotFound, selection.location >= 0,
              selection.location < Int(Int32.max)
        else { return nil }
        var location = selection.location
        if let markedCaretOffset {
            // The text before the caret must not include the text being typed.
            let marked = client.markedRange()
            if marked.location != NSNotFound, marked.location >= 0, marked.length > 0,
               marked.location <= location {
                location = marked.location
            } else {
                location = max(location - markedCaretOffset, 0)
            }
        }
        if location == 0 {
            if afterOwnCommit {
                implausible = true
                return nil
            }
            return CaretContext(location: 0, before: "")
        }
        let length = min(location, readLength)
        guard let text = client.string(in: NSRange(location: location - length, length: length))
        else { return nil }
        // The range may have started in the middle of a surrogate pair; the half
        // character arrives as U+FFFD.
        var scalars = text.unicodeScalars
        if length < location, scalars.first == "\u{FFFD}" { scalars.removeFirst() }
        return CaretContext(location: location, before: String(scalars))
    }
}

/// IMKTextInput behind the TextClient protocol.
///
/// Every call is guarded: the proxy can raise when the app has gone away, and
/// apps answer nil, NSNotFound, garbage ranges and zero, infinite or huge
/// rectangles. Calls that take a pointer InputMethodKit writes through, or
/// return an object Swift would bridge unchecked, go through
/// HohoClientCalls.m, which always passes real pointers and checks classes.
/// A nil pointer there crashed the process (SIGSEGV, not an exception).
public final class IMKTextClient: TextClient {
    private let client: IMKTextInput

    public init(_ client: IMKTextInput) {
        self.client = client
    }

    public convenience init?(sender: Any?) {
        guard let client = sender as? IMKTextInput else { return nil }
        self.init(client)
    }

    /// A range an app answered, made safe to compute with: an impossible
    /// location becomes NSNotFound, an impossible length becomes 0.
    static func sanitized(_ range: NSRange) -> NSRange {
        guard range.location != NSNotFound, range.location >= 0, range.location < Int(Int32.max)
        else { return notFoundRange }
        var range = range
        if range.length < 0 || range.length >= Int(Int32.max) { range.length = 0 }
        return range
    }

    public func selectedRange() -> NSRange {
        Self.sanitized(conversionSelection())
    }

    public func conversionSelection() -> NSRange {
        var range = notFoundRange
        _ = HohoTry { range = self.client.selectedRange() }
        return range
    }

    public func markedRange() -> NSRange {
        var range = notFoundRange
        _ = HohoTry { range = self.client.markedRange() }
        return Self.sanitized(range)
    }

    public func string(in range: NSRange) -> String? {
        guard range.location != NSNotFound, range.location >= 0, range.length > 0,
              range.length < Int(Int32.max)
        else { return nil }
        return HohoClientString(client, range)
    }

    public func insertText(_ text: String, replacementRange: NSRange) {
        if !HohoTry({ self.client.insertText(text, replacementRange: replacementRange) }) {
            Log.error("client raised in insertText")
        }
    }

    public func setMarkedText(
        _ text: NSAttributedString, selectionRange: NSRange, replacementRange: NSRange
    ) {
        let done = HohoTry {
            self.client.setMarkedText(
                text, selectionRange: selectionRange, replacementRange: replacementRange)
        }
        if !done { Log.error("client raised in setMarkedText") }
    }

    /// At most this many characters are tried when walking back.
    static let caretWalkLimit = 64

    public func caretRect(markedIndex index: Int) -> NSRect? {
        // Some apps answer a zero rectangle for an index inside the text being
        // typed; walk back to its start before giving up.
        var index = min(max(index, 0), Self.caretWalkLimit)
        while true {
            var rect = NSRect.zero
            // A call that raised will raise again; do not repeat it per character.
            guard HohoClientLineRect(client, UInt(index), &rect) else { break }
            if let usable = Self.usableRect(rect) { return usable }
            if index == 0 { break }
            index -= 1
        }
        var range = markedRange()
        if range.location == NSNotFound { range = selectedRange() }
        guard range.location != NSNotFound else { return nil }
        var rect = NSRect.zero
        guard HohoClientFirstRect(client, range, &rect) else { return nil }
        return Self.usableRect(rect)
    }

    /// Screen coordinates are far below this; a larger value is an app's garbage.
    static let coordinateLimit: CGFloat = 1_000_000

    /// The rectangle if it can stand for the caret, nil when it says nothing:
    /// not finite, absurdly large, or at the screen's origin (what apps that
    /// cannot tell answer). A negative size is turned round.
    static func usableRect(_ rect: NSRect) -> NSRect? {
        let values = [rect.origin.x, rect.origin.y, rect.size.width, rect.size.height]
        guard values.allSatisfy({ $0.isFinite && abs($0) < coordinateLimit }) else { return nil }
        let rect = rect.standardized
        guard rect.origin != .zero else { return nil }
        return rect
    }

    public func selectInputMode(_ identifier: String) {
        _ = HohoTry { self.client.selectMode(identifier) }
    }

    /// The app this text field belongs to.
    public var bundleIdentifier: String? {
        HohoClientBundleIdentifier(client)
    }
}
