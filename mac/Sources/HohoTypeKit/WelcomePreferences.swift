/// A draft shared by the welcome screens. Only Finish writes to the engine.
struct WelcomePreferences: Equatable {
    private typealias Key = TypingSettings.Key
    private let initial: TypingSettings
    private var enabled: Set<String>
    private var translation: String

    var primary: String {
        didSet {
            if TypingSettings.chineseMethods.contains(primary) { enabled.insert(primary) }
        }
    }
    var script: String
    var punctuation: String
    var leftShift: String
    var rightShift: String

    init(_ settings: TypingSettings = TypingSettings()) {
        initial = settings
        let inputs = TypingSettings.readingNames + TypingSettings.extraLanguageNames
        enabled = Set(inputs.filter(settings.isEnabled))
        translation = settings.translation
        primary = settings.availablePrimary.contains(settings.primary) ? settings.primary : "auto"
        script = settings.script
        punctuation = settings.punctuationSelection
        leftShift = settings.leftShift
        rightShift = settings.rightShift
    }

    func isEnabled(_ name: String) -> Bool { enabled.contains(name) }

    mutating func setInput(_ name: String, enabled: Bool) {
        guard TypingSettings.readingNames.contains(name)
            || TypingSettings.extraLanguageNames.contains(name) else { return }
        if enabled {
            self.enabled.insert(name)
        } else {
            self.enabled.remove(name)
            if primary == name { primary = "auto" }
        }
    }

    var availablePrimary: [String] { ["auto"] + TypingSettings.chineseMethods.filter(isEnabled) }

    var hasInput: Bool {
        TypingSettings.chineseMethods.contains(where: isEnabled)
            || TypingSettings.inputLanguages.contains(where: isEnabled)
    }

    var isValid: Bool {
        let shifts = ["english", "double_english", "next", "none"]
        return hasInput && availablePrimary.contains(primary)
            && ["traditional", "taiwan", "simplified"].contains(script)
            && ["auto", "half", "full"].contains(punctuation)
            && shifts.contains(leftShift) && shifts.contains(rightShift)
    }

    mutating func useChineseOnly() {
        enabled.formIntersection(TypingSettings.chineseMethods)
        if enabled.isEmpty { enabled.insert("quick") }
        // A legacy fixed translation target could still show a disabled language.
        if initial.automaticTranslation { translation = "follow" }
    }

    mutating func useChineseAndEnglish() {
        useChineseOnly()
        enabled.insert("english")
        let suggestions = TypingSettings.suggestionGroups + ["en2zh"]
        enabled.formUnion(suggestions.filter(initial.isEnabled))
    }

    var changes: [String: Any] {
        var patch: [String: Any] = [:]
        if primary != initial.primary { patch[Key.primary] = primary }
        if script != initial.script { patch[Key.script] = script }
        if leftShift != initial.leftShift { patch[Key.leftShift] = leftShift }
        if rightShift != initial.rightShift { patch[Key.rightShift] = rightShift }
        if translation != initial.translation { patch[Key.translation] = translation }
        if punctuation != initial.punctuationSelection {
            patch[Key.autoPunctuation] = punctuation == "auto"
            if punctuation != "auto" { patch[Key.punctuation] = punctuation }
        }
        // Readings accept a partial object. Additional languages require a complete list.
        var readings: [String: Bool] = [:]
        for name in TypingSettings.readingNames where isEnabled(name) != initial.isEnabled(name) {
            readings[name] = isEnabled(name)
        }
        if !readings.isEmpty { patch[Key.readings] = readings }
        let extras = TypingSettings.extraLanguageNames.filter(isEnabled)
        if extras != initial.extraLanguages { patch[Key.extraLanguages] = extras }
        return patch
    }

    func save(to engine: EngineSettingsAccess) -> Bool {
        guard isValid else { return false }
        let patch = changes
        return patch.isEmpty || engine.setSettings(patch)
    }
}
