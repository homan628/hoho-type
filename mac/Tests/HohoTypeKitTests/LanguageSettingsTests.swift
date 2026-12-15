import AppKit
import XCTest

@testable import HohoTypeKit

final class LanguageSettingsTests: XCTestCase {
    func testDailyOptionsRoundTripAndRejectChangesTogetherWithEngine() {
        let engine = MemoryEngineSettings()
        let model = TypingSettingsModel { engine }
        let options: [(String, KeyPath<TypingSettings, Bool>, Bool)] = [
            ("fuzzy_jyutping", \.fuzzyJyutping, false),
            ("fuzzy_pinyin", \.fuzzyPinyin, false),
            ("typo_correction", \.typoCorrection, true),
            ("paired_punctuation", \.pairedPunctuation, false),
            ("quick_phrases", \.quickPhrases, true),
            ("compact_candidates", \.compactCandidates, true),
            ("smart_alphanumeric", \.smartAlphanumeric, true),
        ]
        for (key, path, initial) in options {
            XCTAssertEqual(model.values[keyPath: path], initial)
            XCTAssertTrue(model.set(key, !initial))
            XCTAssertEqual(model.values[keyPath: path], !initial)
            model.reload()
            XCTAssertEqual(model.values[keyPath: path], !initial)
            engine.accepts = false
            XCTAssertFalse(model.set(key, initial))
            XCTAssertEqual(model.values[keyPath: path], !initial)
            engine.accepts = true
        }
        XCTAssertEqual(engine.writes.count, options.count)
    }

    func testSingleTapOnBothSidesAndNewLanguageOptionsRoundTrip() {
        let access = MemoryEngineSettings(["left_shift": "double_english", "right_shift": "double_english"])
        let model = TypingSettingsModel { access }
        XCTAssertTrue(model.set("left_shift", "english"))
        XCTAssertTrue(model.set("right_shift", "english"))
        XCTAssertTrue(model.set("script", "taiwan"))
        model.reload()
        XCTAssertEqual(model.values.leftShift, "english")
        XCTAssertEqual(model.values.rightShift, "english")
        XCTAssertEqual(model.values.script, "taiwan")
        XCTAssertEqual(model.values.translation, "follow")
        for choice in ["manual", "off", "auto", "english", "japanese", "follow"] {
            XCTAssertTrue(model.set("translation", choice))
            model.reload()
            XCTAssertEqual(model.values.translation, choice)
        }
        XCTAssertTrue(model.values.isEnabled("en2zh"))
        XCTAssertTrue(model.setInput("japanese", enabled: false))
        XCTAssertEqual(model.values.translation, "follow")
        XCTAssertFalse(model.values.isEnabled("japanese"))
    }

    func testLanguageGroupsHaveNoDuplicatesOrMissingChoices() {
        let groups = TypingSettings.chineseMethods + TypingSettings.inputLanguages
            + TypingSettings.suggestionGroups + ["en2zh"]
        XCTAssertEqual(Set(groups), Set(TypingSettings.readingNames + TypingSettings.extraLanguageNames))
        XCTAssertEqual(groups.count, Set(groups).count)
    }

    func testTurningOffThePrimaryMethodChangesBothSettingsTogether() {
        let engine = MemoryEngineSettings(["primary": "quick", "readings": ["cangjie": false]])
        let model = TypingSettingsModel { engine }
        XCTAssertEqual(model.values.availablePrimary, ["auto", "quick", "jyutping", "pinyin"])
        engine.accepts = false
        XCTAssertFalse(model.setInput("quick", enabled: false))
        XCTAssertEqual(model.values.primary, "quick")
        XCTAssertEqual(model.values.readings["quick"], true)
        engine.accepts = true
        XCTAssertTrue(model.setInput("quick", enabled: false))
        XCTAssertEqual(engine.writes.count, 1)
        XCTAssertEqual(engine.writes.first?["primary"] as? String, "auto")
        XCTAssertEqual(engine.writes.first?["readings"] as? [String: Bool], ["quick": false])
        model.reload()
        XCTAssertEqual(model.values.primary, "auto")
        XCTAssertEqual(model.values.availablePrimary, ["auto", "jyutping", "pinyin"])
        XCTAssertFalse(model.setInput("unknown", enabled: true))
        XCTAssertTrue(model.setInput("japanese", enabled: false))
        XCTAssertTrue(model.setInput("ko", enabled: true))
        XCTAssertEqual(model.values.readings["japanese"], false)
        XCTAssertTrue(model.values.extraLanguages.contains("ko"))
        XCTAssertEqual(model.values.translation, "follow")
    }

    func testHanCommaPreferenceSurvivesManualModeAndReload() throws {
        let engine = try makeStubEngine()
        let model = TypingSettingsModel { engine }
        XCTAssertFalse(model.values.preferJapaneseComma)
        XCTAssertTrue(model.setPunctuation("auto"))
        XCTAssertTrue(model.set(TypingSettings.Key.preferJapaneseComma, true))
        XCTAssertTrue(model.setPunctuation("half"))
        model.reload()
        XCTAssertTrue(model.values.preferJapaneseComma)
        XCTAssertEqual(model.values.punctuationSelection, "half")
        XCTAssertTrue(model.setPunctuation("auto"))
        model.reload()
        XCTAssertTrue(model.values.preferJapaneseComma)
    }

    func testLanguageChoicesAreIndependentFromExistingReadingsAndAllCanBeOff() {
        let engine = MemoryEngineSettings(["readings": ["japanese": false]])
        let model = TypingSettingsModel { engine }
        XCTAssertEqual(model.values.extraLanguages, ["brands", "people", "places"])
        XCTAssertEqual(TypingSettings.extraLanguageNames, ["de", "fr", "es", "it", "ko", "brands", "people", "places"])
        for id in TypingSettings.extraLanguageNames.reversed() {
            XCTAssertTrue(model.setExtraLanguage(id, enabled: true))
        }
        XCTAssertEqual(engine.values["extra_languages"] as? [String], TypingSettings.extraLanguageNames)
        XCTAssertEqual(model.values.readings["japanese"], false)
        XCTAssertTrue(engine.writes.allSatisfy { $0.keys.count == 1 && $0["extra_languages"] != nil })
        for id in TypingSettings.extraLanguageNames {
            XCTAssertTrue(model.setExtraLanguage(id, enabled: false))
        }
        model.reload()
        XCTAssertEqual(model.values.extraLanguages, [])
        XCTAssertEqual(model.values.readings["quick"], true)
        XCTAssertFalse(model.setExtraLanguage("unknown", enabled: true))
        engine.accepts = false
        XCTAssertFalse(model.setExtraLanguage("de", enabled: true))
        XCTAssertTrue(model.values.extraLanguages.isEmpty)
    }

    func testPunctuationSelectionCommitsInOneWriteAndRetainsTheFallbackWidth() {
        let engine = MemoryEngineSettings(["punctuation": "full"])
        let model = TypingSettingsModel { engine }
        XCTAssertEqual(model.values.punctuationSelection, "full")
        XCTAssertTrue(model.setPunctuation("auto"))
        XCTAssertEqual(model.values.punctuationSelection, "auto")
        XCTAssertEqual(model.values.punctuation, "full")
        XCTAssertEqual(engine.values["auto_punctuation"] as? Bool, true)
        model.reload()
        XCTAssertEqual(model.values.punctuationSelection, "auto")
        XCTAssertTrue(model.setPunctuation("half"))
        XCTAssertEqual(engine.writes.count, 2)
        XCTAssertEqual(engine.writes.last?["auto_punctuation"] as? Bool, false)
        XCTAssertEqual(engine.writes.last?["punctuation"] as? String, "half")
        XCTAssertEqual(model.values.punctuationSelection, "half")
        XCTAssertFalse(model.setPunctuation("unknown"))
        XCTAssertTrue(model.setPunctuation("auto"))
        engine.accepts = false
        XCTAssertFalse(model.setPunctuation("full"))
        XCTAssertTrue(model.values.autoPunctuation)
        XCTAssertEqual(model.values.punctuation, "half")
    }

    func testAutomaticChangesUpdateTheMenuWithoutTriggeringRepeatedBadges() throws {
        let engine = try makeStubEngine()
        let model = TypingSettingsModel { engine }
        XCTAssertTrue(model.setPunctuation("auto"))
        let status = FakeStatus()
        let client = FakeTextClient()
        let session = ClientSession(
            engine: engine, systemModeIdentifier: InputModes.mixed,
            display: FakeDisplay(), status: status, keyPoster: FakeKeyPoster())
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        XCTAssertEqual(session.state?.label, "中 自")
        for width in ["full", "half", "full"] {
            let json = #"{"handled":true,"mode":"mixed","punctuation":"\#(width)","auto_punctuation":true}"#
            let reply = try XCTUnwrap(EngineReply.parse(Data(json.utf8)))
            XCTAssertTrue(reply.autoPunctuation)
            session.replyForTesting = { _ in reply }
            XCTAssertTrue(session.handle(Keys.character(","), client: client))
            XCTAssertEqual(session.fullWidthPunctuation, width == "full")
        }
        XCTAssertTrue(status.labels.isEmpty)
        var switched = EngineReply()
        switched.mode = .mixed
        switched.only = .quick
        switched.punctuation = .full
        switched.autoPunctuation = true
        session.replyForTesting = { _ in switched }
        _ = session.handle(Keys.character(","), client: client)
        XCTAssertEqual(status.labels, ["速 自"], "a mode change still deserves a badge")
        session.replyForTesting = nil
        session.setFullWidthPunctuation(true, client: client)
        model.reload()
        XCTAssertFalse(model.values.autoPunctuation)
        XCTAssertEqual(model.values.punctuationSelection, "full")
        XCTAssertEqual(status.labels, ["速 自", "中 全"])
    }

    func testLanguagesFitInTheSettingsWindowAndHaveLocalizedLabels() throws {
        let resources = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Resources")
        defer { Strings.table = nil }
        for language in ["en", "ja", "zh-Hant"] {
            Strings.table = Strings.load(resources: resources, language: language)
            for name in TypingSettings.extraLanguageNames {
                let title = try XCTUnwrap(Strings.table?["settings.reading." + name])
                XCTAssertEqual(LanguageSettingsView.readingName(name), title)
            }
            XCTAssertNotNil(Strings.table?["settings.width.auto"])
            let engine = MemoryEngineSettings([
                "extra_languages": TypingSettings.extraLanguageNames, "auto_punctuation": true,
            ])
            let content = SettingsWindowController.makeContentView(
                appearance: AppearanceModel(store: MemoryAppearanceStore()),
                typing: TypingSettingsModel { engine }, section: .languages)
            let window = SettingsWindowController.makeWindow(content: content, size: CGSize(width: 640, height: 560))
            window.layoutIfNeeded()
            content.layoutSubtreeIfNeeded()
            XCTAssertEqual(content.bounds.width, 640, accuracy: 1, language)
            func firstScroll(_ view: NSView) -> NSScrollView? {
                if let scroll = view as? NSScrollView { return scroll }
                for child in view.subviews {
                    if let scroll = firstScroll(child) { return scroll }
                }
                return nil
            }
            let scroll = try XCTUnwrap(firstScroll(content))
            let document = try XCTUnwrap(scroll.documentView)
            XCTAssertLessThanOrEqual(document.bounds.width, scroll.contentSize.width + 1, language)
            XCTAssertFalse(window.isVisible)
        }
    }
}
