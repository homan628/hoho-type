import Foundation

/// The engine's answer to a key, a click, finish or a mode switch (see include/hoho.h).
public struct EngineReply: Equatable {
    public struct Segment: Equatable {
        public var start: Int
        public var length: Int
        public var focused: Bool

        public init(start: Int, length: Int, focused: Bool) {
            self.start = start
            self.length = length
            self.focused = focused
        }
    }

    public struct Preedit: Equatable {
        public var text: String
        /// Caret position in Unicode scalars.
        public var caret: Int
        public var segments: [Segment]

        public init(text: String, caret: Int, segments: [Segment] = []) {
            self.text = text
            self.caret = caret
            self.segments = segments
        }
    }

    public struct Candidate: Equatable {
        public var label: String
        public var text: String
        public var note: String
        public var canCustomize: Bool
        /// Dictionary spelling for reading codes if the display script differs.
        public var base: String?
        /// Manual pin only. Automatic learning never sets this flag.
        public var pinned: Bool
        /// All labels known to the engine, with the primary one first.
        public var sources: [String]
        public var preference: String?
        /// Selections of this exact candidate for the complete input code.
        public var pickCount: Int?
        /// Alternate shape code, independent of source-label visibility.
        public var codeHint: String?

        public init(
            label: String, text: String, note: String = "", canCustomize: Bool = false, base: String? = nil,
            pinned: Bool = false, sources: [String] = [], preference: String? = nil, pickCount: Int? = nil,
            codeHint: String? = nil
        ) {
            self.label = label
            self.text = text
            self.note = note
            self.canCustomize = canCustomize
            self.base = base
            self.pinned = pinned
            self.sources = sources
            self.preference = preference
            self.pickCount = pickCount
            self.codeHint = codeHint?.isEmpty == false ? codeHint : nil
        }
    }

    public enum Mode: String, Equatable {
        case mixed
        case english
    }

    public enum Punctuation: String, Equatable {
        case half
        case full
    }

    /// The one reading mixed typing is using, when it uses one only.
    public enum Only: String, Equatable {
        case quick
        case cangjie
        case jyutping
        case pinyin
    }

    public var handled = false
    /// Unicode scalars to remove before the caret, before anything else.
    public var deleteBefore = 0
    public var commit: String?
    public var preedit: Preedit?
    public var candidates: [Candidate] = []
    public var highlighted: Int?
    public var page = 0
    public var pageCount = 1
    /// The letters being typed, when the text being typed shows a candidate.
    public var input: String?
    public var mode: Mode?
    /// The width punctuation is typed in right now.
    public var punctuation: Punctuation?
    /// The effective width can change with each candidate in automatic mode.
    public var autoPunctuation = false
    /// While `mode` is mixed: the one reading it uses, nil when it uses them all.
    public var only: Only?
    /// Milliseconds after which the engine wants hoho_session_wake, unless another
    /// call on the session comes first (a Shift key let go alone switches then).
    public var wakeMs: Int?

    public init() {}

    /// The answer used when the engine's JSON cannot be read: do nothing and let
    /// the key go to the app.
    public static let passThrough = EngineReply()

    /// A bug in the engine must not make the shell delete a large part of a document.
    public static let deleteBeforeLimit = 256
    /// The longest the shell waits before waking the engine.
    public static let wakeLimitMs = 5000

    public static func parse(_ json: Data) -> EngineReply? {
        guard let object = try? JSONSerialization.jsonObject(with: json),
              let fields = object as? [String: Any]
        else { return nil }

        var reply = EngineReply()
        reply.handled = fields["handled"] as? Bool ?? false
        reply.deleteBefore = min(max(integer(fields["delete_before"]) ?? 0, 0), deleteBeforeLimit)
        if let commit = fields["commit"] as? String, !commit.isEmpty {
            reply.commit = commit
        }
        if let preedit = fields["preedit"] as? [String: Any] {
            reply.preedit = parsePreedit(preedit)
        }
        if let candidates = fields["candidates"] as? [Any] {
            reply.candidates = candidates.compactMap { item in
                guard let item = item as? [String: Any], let text = item["text"] as? String else {
                    return nil
                }
                return Candidate(
                    label: item["label"] as? String ?? "",
                    text: text,
                    note: item["note"] as? String ?? "",
                    canCustomize: item["can_customize"] as? Bool ?? false,
                    base: item["base"] as? String,
                    pinned: item["pinned"] as? Bool ?? false,
                    sources: item["sources"] as? [String] ?? [],
                    preference: item["preference"] as? String,
                    pickCount: integer(item["pick_count"]).flatMap { $0 > 0 ? $0 : nil },
                    codeHint: item["code_hint"] as? String
                )
            }
        }
        if let highlighted = integer(fields["highlighted"]),
           reply.candidates.indices.contains(highlighted) {
            reply.highlighted = highlighted
        }
        reply.pageCount = max(integer(fields["page_count"]) ?? 1, 1)
        if let input = fields["input"] as? String, !input.isEmpty { reply.input = input }
        reply.page = min(max(integer(fields["page"]) ?? 0, 0), reply.pageCount - 1)
        if let mode = fields["mode"] as? String {
            reply.mode = Mode(rawValue: mode)
        }
        reply.autoPunctuation = fields["auto_punctuation"] as? Bool ?? false
        if let punctuation = fields["punctuation"] as? String {
            reply.punctuation = Punctuation(rawValue: punctuation)
        }
        if let only = fields["only"] as? String {
            reply.only = Only(rawValue: only)
        }
        if let wake = integer(fields["wake_ms"]), wake >= 0 {
            reply.wakeMs = min(wake, wakeLimitMs)
        }
        return reply
    }

    private static func parsePreedit(_ fields: [String: Any]) -> Preedit? {
        guard let text = fields["text"] as? String, !text.isEmpty else { return nil }
        let count = text.unicodeScalars.count
        let caret = min(max(integer(fields["caret"]) ?? count, 0), count)
        var segments: [Segment] = []
        for item in fields["segments"] as? [Any] ?? [] {
            guard let item = item as? [String: Any],
                  let start = integer(item["start"]),
                  let length = integer(item["length"]),
                  start >= 0, length > 0, start < count
            else { continue }
            segments.append(Segment(
                start: start,
                length: min(length, count - start),
                focused: item["focused"] as? Bool ?? false
            ))
        }
        return Preedit(text: text, caret: caret, segments: segments)
    }

    /// JSON numbers arrive as NSNumber; a Bool is one too and must not count as a number.
    private static func integer(_ value: Any?) -> Int? {
        guard let number = value as? NSNumber, CFGetTypeID(number) != CFBooleanGetTypeID() else {
            return nil
        }
        let double = number.doubleValue
        guard double.isFinite, abs(double) < 1e9 else { return nil }
        return number.intValue
    }
}
