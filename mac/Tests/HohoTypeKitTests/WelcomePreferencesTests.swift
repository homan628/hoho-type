import XCTest

@testable import HohoTypeKit

final class WelcomePreferencesTests: XCTestCase {
    func testReopeningPreservesExistingChoicesAndUnrelatedSettings() {
        let engine = MemoryEngineSettings([
            "primary": "pinyin", "readings": ["quick": false, "japanese": false],
            "extra_languages": ["fr", "people"], "script": "taiwan",
            "punctuation": "full", "auto_punctuation": true,
            "left_shift": "next", "right_shift": "double_english",
            "shift_cycle": ["mixed", "cangjie", "direct"], "learning": false,
        ])
        let draft = WelcomePreferences(TypingSettings(engine: engine.settings()))
        XCTAssertEqual(draft.primary, "pinyin")
        XCTAssertFalse(draft.isEnabled("quick"))
        XCTAssertTrue(draft.isEnabled("fr"))
        XCTAssertTrue(draft.isEnabled("people"))
        XCTAssertEqual(draft.script, "taiwan")
        XCTAssertEqual(draft.punctuation, "auto")
        XCTAssertEqual(draft.leftShift, "next")
        XCTAssertEqual(draft.rightShift, "double_english")
        XCTAssertTrue(draft.changes.isEmpty)
        XCTAssertTrue(draft.save(to: engine))
        XCTAssertTrue(engine.writes.isEmpty)
    }

    func testSelectingPrimaryEnablesItAndDisablingItReturnsToAutomatic() {
        var draft = WelcomePreferences()
        draft.setInput("cangjie", enabled: false)
        XCTAssertFalse(draft.availablePrimary.contains("cangjie"))
        draft.primary = "cangjie"
        XCTAssertTrue(draft.isEnabled("cangjie"))
        XCTAssertTrue(draft.availablePrimary.contains("cangjie"))
        draft.setInput("cangjie", enabled: false)
        XCTAssertEqual(draft.primary, "auto")
        XCTAssertTrue(draft.isValid)
        let old = TypingSettings(engine: ["primary": "quick", "readings": ["quick": false]])
        XCTAssertEqual(WelcomePreferences(old).primary, "auto")
    }

    func testNamesEmojiAndLookupAloneCannotBeSavedAsAnInputMethod() {
        let engine = MemoryEngineSettings()
        var draft = WelcomePreferences()
        for name in TypingSettings.chineseMethods + TypingSettings.inputLanguages {
            draft.setInput(name, enabled: false)
        }
        XCTAssertTrue(draft.isEnabled("brands"))
        XCTAssertTrue(draft.isEnabled("emoji"))
        XCTAssertTrue(draft.isEnabled("en2zh"))
        XCTAssertFalse(draft.hasInput)
        XCTAssertFalse(draft.save(to: engine))
        XCTAssertTrue(engine.writes.isEmpty)
        draft.setInput("ko", enabled: true)
        XCTAssertTrue(draft.hasInput)
        XCTAssertTrue(draft.save(to: engine))
        XCTAssertEqual(engine.writes.count, 1)
    }

    func testPresetChangesPreserveChosenMethodsAndLocalNamePreferences() {
        var draft = WelcomePreferences(TypingSettings(engine: [
            "primary": "jyutping", "readings": ["pinyin": false],
            "extra_languages": ["ko", "people"], "translation": "auto",
        ]))
        draft.useChineseOnly()
        XCTAssertEqual(draft.primary, "jyutping")
        XCTAssertFalse(draft.isEnabled("pinyin"))
        XCTAssertTrue(draft.isEnabled("jyutping"))
        for name in TypingSettings.inputLanguages + TypingSettings.suggestionGroups + ["en2zh"] {
            XCTAssertFalse(draft.isEnabled(name), name)
        }
        XCTAssertEqual(draft.changes["translation"] as? String, "follow")
        draft.useChineseAndEnglish()
        XCTAssertTrue(draft.isEnabled("english"))
        XCTAssertTrue(draft.isEnabled("people"))
        XCTAssertFalse(draft.isEnabled("brands"))
        XCTAssertFalse(draft.isEnabled("japanese"))
        XCTAssertFalse(draft.isEnabled("ko"))
        XCTAssertTrue(draft.isValid)
    }

    func testPresetCanRecoverWhenEveryLanguageWasDeselected() {
        var draft = WelcomePreferences()
        for name in TypingSettings.chineseMethods + TypingSettings.inputLanguages {
            draft.setInput(name, enabled: false)
        }
        draft.useChineseOnly()
        XCTAssertTrue(draft.isValid)
        XCTAssertTrue(TypingSettings.chineseMethods.contains(where: draft.isEnabled))
        XCTAssertFalse(draft.isEnabled("english"))
    }

    func testOneWriteContainsOnlyEditsInEngineOrderAndFailureCanBeRetried() {
        let engine = MemoryEngineSettings(["learning": false, "punctuation": "full"])
        var draft = WelcomePreferences(TypingSettings(engine: engine.settings()))
        draft.primary = "quick"
        draft.setInput("pinyin", enabled: false)
        draft.setInput("ko", enabled: true)
        draft.setInput("fr", enabled: true)
        draft.setInput("brands", enabled: false)
        draft.script = "simplified"
        draft.punctuation = "auto"
        draft.leftShift = "english"
        draft.rightShift = "next"
        XCTAssertTrue(engine.writes.isEmpty)
        engine.accepts = false
        XCTAssertFalse(draft.save(to: engine))
        XCTAssertTrue(engine.writes.isEmpty)
        engine.accepts = true
        XCTAssertTrue(draft.save(to: engine))
        XCTAssertEqual(engine.writes.count, 1)
        let patch = engine.writes[0]
        XCTAssertEqual(patch["readings"] as? [String: Bool], ["pinyin": false])
        XCTAssertEqual(patch["extra_languages"] as? [String], ["fr", "ko", "people", "places"])
        XCTAssertEqual(patch["primary"] as? String, "quick")
        XCTAssertEqual(patch["script"] as? String, "simplified")
        XCTAssertEqual(patch["left_shift"] as? String, "english")
        XCTAssertEqual(patch["right_shift"] as? String, "next")
        XCTAssertEqual(patch["auto_punctuation"] as? Bool, true)
        XCTAssertNil(patch["punctuation"])
        XCTAssertNil(patch["learning"])
        let saved = TypingSettings(engine: engine.settings())
        XCTAssertFalse(saved.learning)
        XCTAssertEqual(saved.punctuation, "full")
        XCTAssertTrue(WelcomePreferences(saved).changes.isEmpty)
    }

    func testManualPunctuationAfterAutomaticIsSavedInOneWrite() {
        var draft = WelcomePreferences(TypingSettings(engine: ["auto_punctuation": true]))
        draft.punctuation = "full"
        XCTAssertEqual(draft.changes["auto_punctuation"] as? Bool, false)
        XCTAssertEqual(draft.changes["punctuation"] as? String, "full")
        draft.punctuation = "auto"
        XCTAssertTrue(draft.changes.isEmpty)
    }

    func testInvalidStringsCannotBeSubmitted() {
        let engine = MemoryEngineSettings()
        let fields: [WritableKeyPath<WelcomePreferences, String>] = [
            \.primary, \.script, \.punctuation, \.leftShift, \.rightShift,
        ]
        for key in fields {
            var draft = WelcomePreferences()
            draft[keyPath: key] = "unknown"
            XCTAssertFalse(draft.isValid)
            XCTAssertFalse(draft.save(to: engine))
        }
        var draft = WelcomePreferences()
        draft.setInput("unknown", enabled: true)
        XCTAssertTrue(draft.changes.isEmpty)
        XCTAssertFalse(draft.isEnabled("unknown"))
        XCTAssertTrue(engine.writes.isEmpty)
    }
}
