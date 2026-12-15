import Foundation
import os

/// The only way the shell writes to the system log.
///
/// Nothing the user types may be logged: no key characters, codes, candidates,
/// committed text or text around the caret. `event` therefore only takes a
/// literal, and `error` takes a literal plus a detail that callers fill with
/// file-system or engine-start messages, never with typed text.
public enum Log {
    private static let logger = Logger(subsystem: InputModes.bundleIdentifier, category: "shell")

    public static func event(_ kind: StaticString) {
        let text = kind.description
        logger.info("\(text, privacy: .public)")
    }

    /// A rare event worth keeping in the log store (info is not kept), so that
    /// what the shell did can be read later with `log show`: a Shift key let
    /// go alone, a restart from the input menu.
    public static func note(_ kind: StaticString) {
        let text = kind.description
        logger.notice("\(text, privacy: .public)")
    }

    /// A duration, for start-up and the like.
    public static func timing(_ kind: StaticString, milliseconds: Double) {
        let text = kind.description
        logger.info("\(text, privacy: .public): \(milliseconds, format: .fixed(precision: 1), privacy: .public) ms")
    }

    public static func error(_ kind: StaticString, detail: String? = nil) {
        let text = kind.description
        if let detail {
            logger.error("\(text, privacy: .public): \(detail, privacy: .public)")
        } else {
            logger.error("\(text, privacy: .public)")
        }
    }
}
