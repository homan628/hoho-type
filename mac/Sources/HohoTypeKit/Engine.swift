import CHoho
import Foundation

/// A key as the engine takes it (HohoKeyEvent without the time and the text before the caret).
public struct KeyInput: Equatable {
    public var key: UInt32
    public var character: UInt32
    public var flags: UInt32

    public init(key: UInt32, character: UInt32 = 0, flags: UInt32 = 0) {
        self.key = key
        self.character = character
        self.flags = flags
    }

    public var isModifier: Bool { key >= UInt32(HOHO_KEY_LEFT_SHIFT) }
    public var hasCommand: Bool { flags & UInt32(HOHO_FLAG_COMMAND) != 0 }

    var togglesChinese: Bool {
        let modifiers = UInt32(HOHO_FLAG_CONTROL | HOHO_FLAG_SHIFT | HOHO_FLAG_OPTION | HOHO_FLAG_COMMAND)
        return key == UInt32(HOHO_KEY_CHARACTER)
            && (character == 70 || character == 102) // F with or without Shift capitalization.
            && flags & modifiers == UInt32(HOHO_FLAG_CONTROL | HOHO_FLAG_SHIFT)
    }
}

public struct EngineOpenError: Error, Equatable {
    public var message: String
}

public enum PreferenceAction: String, Codable, CaseIterable {
    case always, chinese, boost, lower, reset, forget

    public var title: String {
        let fallback: String
        switch self {
        case .always: fallback = "永遠置頂"
        case .chinese: fallback = "中文優先置頂"
        case .boost: fallback = "提高排名"
        case .lower: fallback = "降低排名"
        case .reset: fallback = "取消自訂"
        case .forget: fallback = "取消自訂並忘記此字的學習"
        }
        return Strings.text("candidate.action." + rawValue, fallback)
    }
}

struct CandidateCode: Decodable {
    let reading: String
    let key: String
}

public struct CandidatePreference: Codable, Equatable {
    public var key: String
    public var text: String
    public var action: PreferenceAction

    public init(key: String, text: String, action: PreferenceAction) {
        self.key = key
        self.text = text
        self.action = action
    }
}

public struct QuickPhrase: Codable, Equatable {
    public let key: String
    public let text: String

    public init(key: String, text: String) {
        self.key = key
        self.text = text
    }
}

public struct LearnedEntry: Codable, Equatable {
    public let text: String
    public let count: Int
    public let streak: Int
    public let day: String
    public let reason: String
    public let score: Int
    public let translationSource: String?

    public init(
        text: String, count: Int, streak: Int, day: String, reason: String, score: Int,
        translationSource: String? = nil
    ) {
        self.text = text
        self.count = count
        self.streak = streak
        self.day = day
        self.reason = reason
        self.score = score
        self.translationSource = translationSource
    }
}

public protocol DailyAccess: AnyObject {
    func snippets() -> [QuickPhrase]?
    @discardableResult func setSnippet(key: String, text: String) -> Bool
    func learningInfo(key: String) -> [LearnedEntry]?
    @discardableResult func resetLearning(key: String) -> Bool
}

public protocol PreferenceAccess: AnyObject {
    func preferences() -> [CandidatePreference]?
    @discardableResult func setPreference(key: String, text: String, action: PreferenceAction) -> Bool
}

extension Notification.Name {
    public static let hohoPreferencesChanged = Notification.Name("org.hohotype.HohoPreferencesChanged")
}

/// The engine of the whole process. Used from the main thread only.
public final class Engine: PreferenceAccess, DailyAccess {
    private let handle: OpaquePointer
    /// True when the linked engine is the stand-in in mac/Sources/HohoStub.
    public let isStub: Bool
    /// The system's input menu as the sessions of this engine see it.
    public let inputMenu = InputMenuState()

    public init(dictionaryFolder: String, userFolder: String) throws {
        var message: UnsafeMutablePointer<CChar>?
        guard let handle = hoho_engine_open(dictionaryFolder, userFolder, &message) else {
            var text = "unknown error"
            if let message {
                text = String(cString: message)
                hoho_string_free(message)
            }
            throw EngineOpenError(message: text)
        }
        self.handle = handle

        isStub = Self.readSettings(handle)["stub"] as? Bool ?? false
    }

    private static func readSettings(_ handle: OpaquePointer) -> [String: Any] {
        guard let settings = hoho_engine_settings(handle) else { return [:] }
        let data = Data(bytes: settings, count: strlen(settings))
        hoho_string_free(settings)
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] ?? [:]
    }

    /// The engine's settings, as the JSON object the header describes.
    public func settings() -> [String: Any] {
        Self.readSettings(handle)
    }

    /// Changes the given settings; the engine saves them in the user's folder.
    /// False when the engine does not accept them, and then nothing changes.
    @discardableResult
    public func setSettings(_ changes: [String: Any]) -> Bool {
        guard let data = try? JSONSerialization.data(withJSONObject: changes),
              let json = String(data: data, encoding: .utf8)
        else { return false }
        return hoho_engine_set_settings(handle, json) == 1
    }

    /// The engine never reads the clock or the time zone; the shell tells it the
    /// zone at start and when it changes. Written only when it differs, so the
    /// settings file is not rewritten at every start.
    public func syncTimeZone(offsetMinutes: Int = TimeZone.current.secondsFromGMT() / 60) {
        let current = (settings()["utc_offset_minutes"] as? NSNumber)?.intValue
        guard current != offsetMinutes else { return }
        if !setSettings(["utc_offset_minutes": offsetMinutes]) {
            Log.error("engine did not take the time zone")
        }
    }

    /// The engine's arrows follow how the menu is laid out (↑ ↓ move the
    /// highlight in a vertical menu, ← → in a horizontal one); the shell tells
    /// it the arrangement at start and when it changes, only when it differs.
    public func syncArrangement(_ arrangement: CandidateArrangement) {
        guard settings()["menu_arrangement"] as? String != arrangement.rawValue else { return }
        if !setSettings(["menu_arrangement": arrangement.rawValue]) {
            Log.error("engine did not take the menu arrangement")
        }
    }

    deinit {
        // Every EngineSession keeps its engine alive, so they are all freed by now.
        hoho_engine_close(handle)
    }

    public func flush() {
        hoho_engine_flush(handle)
    }

    func toggleChinese(_ text: String) -> String? {
        guard !text.utf8.contains(0), let value = hoho_engine_toggle_chinese(handle, text) else { return nil }
        defer { hoho_string_free(value) }
        return String(validatingUTF8: value)
    }

    func codes(for text: String) -> [CandidateCode]? {
        guard !text.utf8.contains(0), let codes = hoho_engine_codes(handle, text) else { return nil }
        defer { hoho_string_free(codes) }
        let data = Data(bytes: codes, count: strlen(codes))
        return try? JSONDecoder().decode([CandidateCode].self, from: data)
    }

    private func decode<T: Decodable>(_ value: UnsafeMutablePointer<CChar>?) -> T? {
        guard let value else { return nil }
        defer { hoho_string_free(value) }
        return try? JSONDecoder().decode(T.self, from: Data(bytes: value, count: strlen(value)))
    }

    public func snippets() -> [QuickPhrase]? {
        decode(hoho_engine_snippets(handle))
    }

    @discardableResult
    public func setSnippet(key: String, text: String) -> Bool {
        guard !key.utf8.contains(0), !text.utf8.contains(0),
              hoho_engine_set_snippet(handle, key, text) == 1 else { return false }
        NotificationCenter.default.post(name: .hohoPreferencesChanged, object: nil)
        return true
    }

    public func learningInfo(key: String) -> [LearnedEntry]? {
        guard !key.utf8.contains(0) else { return nil }
        return decode(hoho_engine_learning_info(handle, key, ClientSession.wallClock()))
    }

    @discardableResult
    public func resetLearning(key: String) -> Bool {
        guard !key.utf8.contains(0), hoho_engine_reset_learning(handle, key) == 1 else { return false }
        NotificationCenter.default.post(name: .hohoPreferencesChanged, object: nil)
        return true
    }

    public func preferences() -> [CandidatePreference]? {
        guard let list = hoho_engine_preferences(handle) else { return nil }
        defer { hoho_string_free(list) }
        let data = Data(bytes: list, count: strlen(list))
        return try? JSONDecoder().decode([CandidatePreference].self, from: data)
    }

    @discardableResult
    public func setPreference(key: String, text: String, action: PreferenceAction) -> Bool {
        guard !key.utf8.contains(0), !text.utf8.contains(0),
              hoho_engine_set_preference(handle, key, text, action.rawValue) == 1 else { return false }
        NotificationCenter.default.post(name: .hohoPreferencesChanged, object: nil)
        return true
    }

    /// Writes everything learned to one file; false when it could not be written.
    public func exportLearning(to url: URL) -> Bool {
        url.withUnsafeFileSystemRepresentation { path in
            path.map { hoho_engine_export_learning(handle, $0) == 1 } ?? false
        }
    }

    /// Adds a file another device exported; false when it could not be read.
    public func importLearning(from url: URL) -> Bool {
        url.withUnsafeFileSystemRepresentation { path in
            path.map { hoho_engine_import_learning(handle, $0) == 1 } ?? false
        }
    }

    /// Forgets everything learned and removes the files.
    public func clearLearning() {
        hoho_engine_clear_learning(handle)
    }

    public func tryClearLearning() -> Bool {
        hoho_engine_try_clear_learning(handle) == 1
    }

    public func makeSession(mode: UInt32) -> EngineSession? {
        guard let session = hoho_session_new(handle, mode) else { return nil }
        return EngineSession(handle: session, engine: self)
    }
}

/// One per text field (one per IMK client).
public final class EngineSession {
    private let handle: OpaquePointer
    /// The engine this session belongs to, for its settings.
    public let engine: Engine

    fileprivate init(handle: OpaquePointer, engine: Engine) {
        self.handle = handle
        self.engine = engine
    }

    deinit {
        hoho_session_free(handle)
    }

    public func key(_ input: KeyInput, timeMs: UInt64, beforeCaret: String?) -> EngineReply {
        Self.withOptionalCString(beforeCaret) { before in
            var event = HohoKeyEvent(
                key: input.key,
                character: input.character,
                flags: input.flags,
                time_ms: timeMs,
                before_caret: before
            )
            return Self.read(hoho_session_key(handle, &event))
        }
    }

    /// The answer to no key (a NULL event): the state as it is, changing nothing.
    public func state() -> EngineReply {
        Self.read(hoho_session_key(handle, nil))
    }

    /// The time a reply's `wakeMs` asked for has passed with no other call.
    public func wake(timeMs: UInt64, beforeCaret: String?) -> EngineReply {
        Self.withOptionalCString(beforeCaret) { before in
            Self.read(hoho_session_wake(handle, timeMs, before))
        }
    }

    public func choose(index: Int, timeMs: UInt64, beforeCaret: String?) -> EngineReply {
        guard let index = UInt32(exactly: index) else { return .passThrough }
        return Self.withOptionalCString(beforeCaret) { before in
            Self.read(hoho_session_choose(handle, index, timeMs, before))
        }
    }

    /// Only the engine knows the true key and underlying spelling for this row.
    public func setPreference(index: Int, action: PreferenceAction) -> EngineReply? {
        guard let index = UInt32(exactly: index),
              let json = hoho_session_set_preference(handle, index, action.rawValue) else { return nil }
        let reply = Self.read(json)
        guard reply.handled, reply.commit == nil, reply.deleteBefore == 0, reply.preedit != nil else {
            return nil
        }
        NotificationCenter.default.post(name: .hohoPreferencesChanged, object: nil)
        return reply
    }

    public func finish(timeMs: UInt64) -> EngineReply {
        Self.read(hoho_session_finish(handle, timeMs))
    }

    public func setMode(_ mode: UInt32, timeMs: UInt64) -> EngineReply {
        Self.read(hoho_session_set_mode(handle, mode, timeMs))
    }

    /// The app acts on a key passed on to it before the deletions of the
    /// same answer reach its text (Chrome's own fields).
    public func setLateEdits(_ on: Bool) {
        hoho_session_set_late_edits(handle, on ? 1 : 0)
    }

    /// The app the field is in, by bundle identifier; nothing is learned in
    /// the apps the settings name.
    public func setApp(_ identifier: String?) {
        Self.withOptionalCString(identifier) { hoho_session_set_app(handle, $0) }
    }

    private static func withOptionalCString<T>(
        _ string: String?, _ body: (UnsafePointer<CChar>?) -> T
    ) -> T {
        guard let string else { return body(nil) }
        return string.withCString { body($0) }
    }

    /// The pointer belongs to the session and is only valid until its next call,
    /// so the answer is decoded straight away.
    private static func read(_ json: UnsafePointer<CChar>?) -> EngineReply {
        guard let json else {
            Log.error("engine returned no answer")
            return .passThrough
        }
        let data = Data(bytes: json, count: strlen(json))
        guard let reply = EngineReply.parse(data) else {
            Log.error("engine answer is not readable JSON")
            return .passThrough
        }
        return reply
    }
}
