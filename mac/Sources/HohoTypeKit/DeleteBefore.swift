import AppKit

/// How the shell removes the characters the engine asks to take back.
public enum DeletePlan: Equatable {
    /// Replace this UTF-16 range of the document (the normal way).
    case replace(NSRange)
    /// Send this many Backspace keys to the app.
    case backspaces(Int)
    /// Nothing can be done; the characters stay.
    case skip
}

public enum DeleteBefore {
    /// Apps known to ignore a replacement range although they report a caret.
    /// Their bundle identifiers go here once seen; none has been found yet.
    public static let appsNeedingBackspace: Set<String> = []

    /// Chromium browsers. Their own fields (the address bar) take a replacement
    /// range later than a key the input method passes on in the same call, so
    /// a space removed as Return goes on is still there when Return acts.
    static let lateEditPrefixes = [
        "com.google.Chrome", "org.chromium.Chromium", "com.microsoft.edgemac",
        "com.brave.Browser", "company.thebrowser.", "com.vivaldi.Vivaldi",
        "com.operasoftware.Opera",
    ]

    public static func editsLate(appIdentifier: String?) -> Bool {
        guard let appIdentifier else { return false }
        return lateEditPrefixes.contains { appIdentifier.hasPrefix($0) }
    }

    /// - Parameters:
    ///   - count: Unicode scalars to remove before the caret.
    ///   - context: what the app says is before the caret, nil if it does not tell.
    ///   - ownTail: what the shell itself inserted last and nothing has touched since.
    ///     The engine only takes back its own commits, so when both are known the
    ///     app's text must end with it; if it does not, the app's caret is stale
    ///     or the app changed the text, and the range cannot be trusted.
    ///   - canPostKeys: the system lets this process send key events.
    public static func plan(
        scalars count: Int, context: CaretContext?, ownTail: String,
        appIdentifier: String? = nil, canPostKeys: Bool
    ) -> DeletePlan {
        guard count > 0 else { return .skip }
        let expected: String? = ownTail.unicodeScalars.count >= count
            ? ScalarMath.suffix(ownTail, scalars: count) : nil
        let forcedKeys = appIdentifier.map(appsNeedingBackspace.contains) ?? false

        if let context, !forcedKeys {
            let actual = ScalarMath.suffix(context.before, scalars: count)
            let complete = actual.unicodeScalars.count == count
                || context.before.utf16.count == context.location
            if complete, expected == nil || expected == actual {
                let length = actual.utf16.count
                return .replace(NSRange(location: context.location - length, length: length))
            }
        }
        guard canPostKeys else { return .skip }
        // Backspace removes a whole character (grapheme), which can be several scalars.
        return .backspaces(expected?.count ?? count)
    }
}

/// Sends keys to the app in front, for apps where a replacement range does not work.
public protocol KeyPoster: AnyObject {
    var canPost: Bool { get }
    func postBackspaces(_ count: Int)
}

/// Needs the Accessibility permission (System Settings, Privacy & Security).
/// Without it `canPost` is false and nothing is sent.
public final class SystemKeyPoster: KeyPoster {
    public init() {}

    public var canPost: Bool { CGPreflightPostEventAccess() }

    public func postBackspaces(_ count: Int) {
        let source = CGEventSource(stateID: .combinedSessionState)
        for _ in 0..<count {
            for keyDown in [true, false] {
                guard let event = CGEvent(
                    keyboardEventSource: source, virtualKey: CGKeyCode(KeyTranslator.KeyCode.backspace),
                    keyDown: keyDown)
                else { continue }
                event.flags = []
                event.post(tap: .cgSessionEventTap)
            }
        }
    }
}
