import Combine
import Foundation

/// Reading and changing the engine's settings (include/hoho.h). The engine
/// conforms; tests and the preview tool use one in memory.
public protocol EngineSettingsAccess: AnyObject {
    func settings() -> [String: Any]
    @discardableResult func setSettings(_ changes: [String: Any]) -> Bool
}

extension Engine: EngineSettingsAccess {}

/// Exporting, merging and clearing what was learned, for the settings window.
public protocol LearningFileAccess: AnyObject {
    func exportLearning(to url: URL) -> Bool
    func importLearning(from url: URL) -> Bool
    func clearLearning()
    func tryClearLearning() -> Bool
}

public extension LearningFileAccess {
    // Older clients can still use clearLearning. A settings window needs
    // explicit confirmation before it can show a successful deletion.
    func tryClearLearning() -> Bool { false }
}

extension Engine: LearningFileAccess {}

/// Engine settings in memory, for tests and the preview tool. Takes every key.
public final class MemoryEngineSettings: EngineSettingsAccess, LearningFileAccess, PreferenceAccess, DailyAccess {
    public private(set) var values: [String: Any]
    public private(set) var writes: [[String: Any]] = []
    /// What was done to the learning, in order: "export", "import" or "clear".
    public private(set) var learningCalls: [String] = []
    /// What the learning calls answer.
    public var learningSucceeds = true
    /// When false, every change is refused, like an engine that does not accept a value.
    public var accepts = true

    public init(_ values: [String: Any] = [:]) {
        self.values = values
    }

    private var shortcuts: [String: String] = [:]
    var learned: [String: [LearnedEntry]] = [:]

    public func snippets() -> [QuickPhrase]? {
        shortcuts.map { QuickPhrase(key: $0.key, text: $0.value) }.sorted { $0.key < $1.key }
    }

    @discardableResult
    public func setSnippet(key: String, text: String) -> Bool {
        guard accepts else { return false }
        shortcuts[key] = text.isEmpty ? nil : text
        return true
    }

    public func learningInfo(key: String) -> [LearnedEntry]? { learned[key] ?? [] }

    @discardableResult
    public func resetLearning(key: String) -> Bool {
        guard accepts else { return false }
        learned[key] = nil
        return true
    }

    private var overrides: [CandidatePreference] = []

    public func preferences() -> [CandidatePreference]? { overrides }

    @discardableResult
    public func setPreference(key: String, text: String, action: PreferenceAction) -> Bool {
        guard accepts else { return false }
        let pin = action == .always || action == .chinese
        overrides.removeAll { item in
            item.key == key && (item.text.utf8.elementsEqual(text.utf8)
                || (pin && (item.action == .always || item.action == .chinese)))
        }
        if action != .reset && action != .forget {
            overrides.append(CandidatePreference(key: key, text: text, action: action))
        }
        return true
    }

    public func settings() -> [String: Any] { values }

    public func setSettings(_ changes: [String: Any]) -> Bool {
        guard accepts else { return false }
        writes.append(changes)
        for (key, value) in changes {
            if key == TypingSettings.Key.readings, let readings = value as? [String: Bool] {
                var merged = values[key] as? [String: Bool] ?? [:]
                merged.merge(readings) { _, new in new }
                values[key] = merged
            } else {
                values[key] = value
            }
        }
        return true
    }

    public func exportLearning(to url: URL) -> Bool {
        learningCalls.append("export")
        return learningSucceeds
    }

    public func importLearning(from url: URL) -> Bool {
        learningCalls.append("import")
        return learningSucceeds
    }

    public func clearLearning() {
        _ = tryClearLearning()
    }

    public func tryClearLearning() -> Bool {
        learningCalls.append("clear")
        guard learningSucceeds else { return false }
        learned.removeAll()
        return true
    }
}

/// The engine settings the settings window shows, with the header's defaults
/// for any the engine does not report. Internal tuning (margins, shift_tap_ms,
/// utc_offset_minutes, page_size) is left out.
public struct TypingSettings: Equatable {
    public enum Key {
        public static let script = "script"
        public static let fuzzyJyutping = "fuzzy_jyutping"
        public static let fuzzyPinyin = "fuzzy_pinyin"
        public static let typoCorrection = "typo_correction"
        public static let pairedPunctuation = "paired_punctuation"
        public static let quickPhrases = "quick_phrases"
        public static let compactCandidates = "compact_candidates"
        public static let smartAlphanumeric = "smart_alphanumeric"
        public static let punctuation = "punctuation"
        public static let autoPunctuation = "auto_punctuation"
        public static let preferJapaneseComma = "prefer_japanese_comma"
        public static let extraLanguages = "extra_languages"
        public static let englishSpace = "english_space"
        public static let browserSpaceLater = "browser_space_later"
        public static let chineseEnglishSpace = "chinese_english_space"
        public static let backspaceTakesBack = "backspace_takes_back"
        public static let inlineCandidate = "inline_candidate"
        public static let leftShift = "left_shift"
        public static let rightShift = "right_shift"
        public static let shiftCycle = "shift_cycle"
        public static let englishAutoCapital = "english_auto_capital"
        public static let capitalAtLineStart = "capital_at_line_start"
        public static let translation = "translation"
        public static let englishContextOrder = "english_context_order"
        public static let japaneseContextOrder = "japanese_context_order"
        public static let primary = "primary"
        public static let homophones = "homophones"
        public static let codeHint = "code_hint"
        public static let primaryDetected = "primary_detected"
        public static let readings = "readings"
        public static let pageKeys = "page_keys"
        public static let japaneseNumbers = "japanese_numbers"
        public static let pinAfter = "pin_after"
        public static let lockAfter = "lock_after"
        public static let learning = "learning"
        public static let noLearningApps = "no_learning_apps"
    }

    /// The apps in which nothing is learned, as the engine has them by default.
    public static let defaultNoLearningApps = [
        "com.1password.1password", "com.agilebits.onepassword7", "com.bitwarden.desktop",
        "com.apple.Passwords", "com.apple.keychainaccess",
    ]

    /// The readings mixed typing can use, in the engine's order.
    public static let readingNames = [
        "quick", "cangjie", "jyutping", "pinyin", "english", "en2zh", "emoji", "japanese",
    ]
    /// Keep the engine's order on disk regardless of the order of toggles.
    public static let additionalLanguages = ["de", "fr", "es", "it", "ko"]
    public static let properNames = ["brands", "people", "places"]
    public static let extraLanguageNames = additionalLanguages + properNames
    /// The ways of typing Chinese that can be the main one.
    static let chineseMethods = ["quick", "cangjie", "jyutping", "pinyin"]
    static let inputLanguages = ["english", "japanese", "ko", "de", "fr", "es", "it"]
    static let suggestionGroups = properNames + ["emoji"]
    public static let primaryNames = ["auto"] + chineseMethods

    var availablePrimary: [String] {
        ["auto"] + Self.chineseMethods.filter { readings[$0] == true }
    }

    func isEnabled(_ name: String) -> Bool {
        readings[name] ?? extraLanguages.contains(name)
    }
    /// How the space after an English word is added, as the engine names them.
    public static let englishSpaceNames = ["auto", "shown", "delayed", "off"]
    /// The ways of typing a Shift key pressed alone can go through, in the
    /// engine's order: mixed, one reading only, and letters straight to the app.
    public static let shiftCycleNames = ["mixed", "quick", "cangjie", "jyutping", "pinyin", "direct"]
    public static let defaultShiftCycle = ["mixed", "direct"]

    public var script = "traditional"
    public var fuzzyJyutping = false
    public var fuzzyPinyin = false
    public var typoCorrection = true
    public var pairedPunctuation = false
    public var quickPhrases = true
    public var compactCandidates = true
    public var smartAlphanumeric = true
    public var punctuation = "half"
    public var autoPunctuation = false
    public var preferJapaneseComma = false
    public var punctuationSelection: String { autoPunctuation ? "auto" : punctuation }
    public var extraLanguages = TypingSettings.properNames
    public var englishSpace = "auto"
    /// In Chrome and other Chromium browsers the space waits for the next English word.
    public var browserSpaceLater = true
    /// A space between Chinese or Japanese and an English word too.
    public var chineseEnglishSpace = false
    public var backspaceTakesBack = false
    /// The text being typed shows the highlighted candidate; the menu shows the letters.
    public var inlineCandidate = true
    /// The two Shift keys expose the same independent actions.
    public var leftShift = "none"
    public var rightShift = "none"
    /// The ways of typing "next" goes through, in order: two or more, none twice.
    public var shiftCycle = TypingSettings.defaultShiftCycle
    public var englishAutoCapital = true
    public var capitalAtLineStart = true
    public var translation = "follow"
    var automaticTranslation: Bool { translation != "off" && translation != "manual" }
    public var englishContextOrder = true
    public var japaneseContextOrder = true
    public var primary = "auto"
    public var homophones = "jyutping"
    public var codeHint = "quick"
    /// "quick", "cangjie", "jyutping", "pinyin" or "unknown"; nil when the engine does not say.
    public var primaryDetected: String?
    public var readings: [String: Bool] = Dictionary(
        uniqueKeysWithValues: TypingSettings.readingNames.map { ($0, true) })
    public var pageKeys = "brackets"
    public var japaneseNumbers = "kanji"
    /// Chosen this many times in a row, a candidate goes to the first place; 0 never.
    public var pinAfter = 3
    /// This many more times in a row, it is locked there; 0 never.
    public var lockAfter = 3
    /// Commits are learned.
    public var learning = true
    /// Bundle identifiers of the apps in which nothing is learned.
    public var noLearningApps = TypingSettings.defaultNoLearningApps

    public init() {}

    public init(engine values: [String: Any]) {
        self.init()
        func word(_ key: String, _ allowed: [String], into value: inout String) {
            if let text = values[key] as? String, allowed.contains(text) { value = text }
        }
        func flag(_ key: String, into value: inout Bool) {
            if let number = values[key] as? NSNumber, CFGetTypeID(number) == CFBooleanGetTypeID() {
                value = number.boolValue
            }
        }
        word(Key.homophones, ["off", "jyutping", "pinyin"], into: &homophones)
        word(Key.codeHint, ["off", "quick", "cangjie", "both"], into: &codeHint)
        word(Key.script, ["traditional", "taiwan", "simplified"], into: &script)
        flag(Key.fuzzyJyutping, into: &fuzzyJyutping)
        flag(Key.fuzzyPinyin, into: &fuzzyPinyin)
        flag(Key.typoCorrection, into: &typoCorrection)
        flag(Key.pairedPunctuation, into: &pairedPunctuation)
        flag(Key.quickPhrases, into: &quickPhrases)
        flag(Key.compactCandidates, into: &compactCandidates)
        flag(Key.smartAlphanumeric, into: &smartAlphanumeric)
        word(Key.punctuation, ["half", "full"], into: &punctuation)
        flag(Key.autoPunctuation, into: &autoPunctuation)
        flag(Key.preferJapaneseComma, into: &preferJapaneseComma)
        if let active = values[Key.extraLanguages] as? [String] {
            extraLanguages = Self.extraLanguageNames.filter(active.contains)
        }
        word(Key.englishSpace, Self.englishSpaceNames, into: &englishSpace)
        flag(Key.browserSpaceLater, into: &browserSpaceLater)
        flag(Key.chineseEnglishSpace, into: &chineseEnglishSpace)
        flag(Key.backspaceTakesBack, into: &backspaceTakesBack)
        flag(Key.inlineCandidate, into: &inlineCandidate)
        word(Key.leftShift, ["none", "double_english", "english", "next"], into: &leftShift)
        word(Key.rightShift, ["none", "double_english", "english", "next"], into: &rightShift)
        if let cycle = values[Key.shiftCycle] as? [String], Self.isShiftCycle(cycle) {
            shiftCycle = cycle
        }
        flag(Key.englishAutoCapital, into: &englishAutoCapital)
        flag(Key.capitalAtLineStart, into: &capitalAtLineStart)
        word(Key.translation, ["follow", "manual", "auto", "english", "japanese", "off"], into: &translation)
        flag("context_order", into: &englishContextOrder)
        flag("context_order", into: &japaneseContextOrder)
        flag(Key.englishContextOrder, into: &englishContextOrder)
        flag(Key.japaneseContextOrder, into: &japaneseContextOrder)
        word(Key.primary, Self.primaryNames, into: &primary)
        primaryDetected = values[Key.primaryDetected] as? String
        if let readings = values[Key.readings] as? [String: Any] {
            for name in Self.readingNames {
                if let number = readings[name] as? NSNumber { self.readings[name] = number.boolValue }
            }
        }
        word(Key.pageKeys, ["brackets", "minus_equal"], into: &pageKeys)
        word(Key.japaneseNumbers, ["kanji", "digits"], into: &japaneseNumbers)
        func count(_ key: String, into value: inout Int) {
            if let number = values[key] as? NSNumber, CFGetTypeID(number) != CFBooleanGetTypeID(),
               (0...1000).contains(number.intValue) {
                value = number.intValue
            }
        }
        count(Key.pinAfter, into: &pinAfter)
        count(Key.lockAfter, into: &lockAfter)
        flag(Key.learning, into: &learning)
        if let apps = values[Key.noLearningApps] as? [String] { noLearningApps = apps }
        if !availablePrimary.contains(primary) { primary = "auto" }
    }

    /// A list the engine takes as `shift_cycle`: two or more known names, none twice.
    public static func isShiftCycle(_ names: [String]) -> Bool {
        names.count >= 2 && Set(names).count == names.count
            && names.allSatisfy(shiftCycleNames.contains)
    }

    /// Either Shift key goes to the next of `shiftCycle`.
    public var usesShiftCycle: Bool { leftShift == "next" || rightShift == "next" }

    /// The ways of typing not in `shiftCycle`, in the engine's order.
    public var notInShiftCycle: [String] {
        Self.shiftCycleNames.filter { !shiftCycle.contains($0) }
    }

    /// `shiftCycle` with `name` one place earlier (`offset` -1) or later (+1);
    /// nil when it is not there or already at that end.
    public func shiftCycle(moving name: String, by offset: Int) -> [String]? {
        guard let index = shiftCycle.firstIndex(of: name),
              shiftCycle.indices.contains(index + offset)
        else { return nil }
        var list = shiftCycle
        list.swapAt(index, index + offset)
        return list
    }

    /// `shiftCycle` without `name`; nil when only two are left.
    public func shiftCycle(removing name: String) -> [String]? {
        guard shiftCycle.count > 2, shiftCycle.contains(name) else { return nil }
        return shiftCycle.filter { $0 != name }
    }

    /// `shiftCycle` with `name` at the end; nil when it is there already or unknown.
    public func shiftCycle(adding name: String) -> [String]? {
        guard notInShiftCycle.contains(name) else { return nil }
        return shiftCycle + [name]
    }
}

/// The engine settings while the settings window is open. Every change goes
/// to the engine at once (which saves it); when the engine refuses it,
/// nothing changes here either.
public final class TypingSettingsModel: ObservableObject {
    @Published public private(set) var values = TypingSettings()
    /// False while the engine is not open: the settings window says so.
    @Published public private(set) var available = false

    private let access: () -> EngineSettingsAccess?

    /// Exporting, merging and clearing what was learned; nil while the engine is not open.
    public var learningFiles: LearningFileAccess? { access() as? LearningFileAccess }
    var dailyAccess: DailyAccess? { access() as? DailyAccess }
    var preferenceAccess: PreferenceAccess? { access() as? PreferenceAccess }

    public init(access: @escaping () -> EngineSettingsAccess?) {
        self.access = access
        reload()
    }

    /// Reads the engine's settings again (the window comes to the front, or
    /// Control+. changed the punctuation meanwhile).
    public func reload() {
        guard let engine = access() else {
            available = false
            return
        }
        available = true
        values = TypingSettings(engine: engine.settings())
    }

    func saveWelcome(_ draft: WelcomePreferences, gate: WelcomeGate) -> Bool {
        guard let engine = access(), draft.save(to: engine) else { return false }
        gate.finish()
        reload()
        return true
    }

    /// Keep the language controls independent of the engine's two storage formats.
    @discardableResult
    func setInput(_ name: String, enabled: Bool) -> Bool {
        guard TypingSettings.readingNames.contains(name) else {
            return setExtraLanguage(name, enabled: enabled)
        }
        var changes: [String: Any] = [TypingSettings.Key.readings: [name: enabled]]
        if !enabled && values.primary == name {
            changes[TypingSettings.Key.primary] = "auto"
        }
        guard let engine = access(), engine.setSettings(changes) else { return false }
        values = TypingSettings(engine: engine.settings())
        return true
    }

    @discardableResult
    public func setExtraLanguage(_ name: String, enabled: Bool) -> Bool {
        guard TypingSettings.extraLanguageNames.contains(name) else { return false }
        let active = TypingSettings.extraLanguageNames.filter {
            $0 == name ? enabled : values.extraLanguages.contains($0)
        }
        return set(TypingSettings.Key.extraLanguages, active)
    }

    /// Fixed width and the automatic switch must be persisted together.
    /// Selecting auto preserves the saved manual width.
    @discardableResult
    public func setPunctuation(_ choice: String) -> Bool {
        guard ["auto", "half", "full"].contains(choice) else { return false }
        var changes: [String: Any] = [TypingSettings.Key.autoPunctuation: choice == "auto"]
        if choice != "auto" { changes[TypingSettings.Key.punctuation] = choice }
        guard let engine = access(), engine.setSettings(changes) else { return false }
        var next = values
        next.autoPunctuation = choice == "auto"
        if !next.autoPunctuation { next.punctuation = choice }
        values = next
        return true
    }

    /// Sends one change to the engine; true when it took it.
    @discardableResult
    public func set(_ key: String, _ value: Any) -> Bool {
        if key == TypingSettings.Key.punctuation {
            guard let width = value as? String else { return false }
            return setPunctuation(width)
        }
        guard let engine = access(), engine.setSettings([key: value]) else {
            Log.error("engine did not take a setting from the settings window")
            return false
        }
        values = TypingSettings(engine: engine.settings())
        return true
    }
}
