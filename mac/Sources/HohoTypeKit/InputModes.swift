import CHoho
import Foundation

/// The entries hoho type has in the system's input menu, as declared in Info.plist.
public enum InputModes {
    public static let bundleIdentifier = "org.hohotype.inputmethod.HohoType"

    public static let mixed = bundleIdentifier + ".Mixed"
    /// Not listed in the input menu. Selected by the shell only so the menu bar
    /// shows the English icon while the engine reports "english".
    public static let english = bundleIdentifier + ".English"

    public static let all = [mixed, english]

    public static func identifier(for mode: EngineReply.Mode) -> String {
        switch mode {
        case .mixed: return mixed
        case .english: return english
        }
    }

    public static func mode(forIdentifier identifier: String) -> EngineReply.Mode? {
        switch identifier {
        case mixed: return .mixed
        case english: return .english
        default: return nil
        }
    }

    /// The HOHO_MODE_* for hoho_session_new and hoho_session_set_mode.
    public static func engineMode(for mode: EngineReply.Mode) -> UInt32 {
        switch mode {
        case .mixed: return UInt32(HOHO_MODE_MIXED)
        case .english: return UInt32(HOHO_MODE_ENGLISH)
        }
    }
}

/// What the shell knows about the system's input menu. There is one input
/// menu, and the way of typing belongs to the engine, not to a text field
/// (include/hoho.h), so this is kept once per engine and shared by every
/// ClientSession. Used from the main thread only.
public final class InputMenuState {
    /// The entry of hoho type the system last said is selected; nil before any.
    var systemIdentifier: String?
    /// Entries asked of the system and not yet answered, oldest first, with the
    /// time asked. An answer found here is the system's echo, never the user's
    /// choice, even when it comes late or to another field.
    var pendingRequests: [(identifier: String, time: UInt64)] = []
    /// The entry last asked for while the system shows another, so each change
    /// is asked for once.
    var lastAsked: String?
    /// The HOHO_MODE_* the shell last told the engine (hoho_session_new or
    /// hoho_session_set_mode). Only the user's choices of an entry go here,
    /// never an entry the shell selected to change the icon.
    var toldEntry: UInt32?

    public init() {}
}
