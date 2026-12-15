import AppKit
import XCTest

@testable import HohoTypeKit

final class DictionarySettingsTests: XCTestCase {
    func testEntriesSaveImmediatelyAndCanBeRemovedWithoutClearingLearning() {
        let engine = MemoryEngineSettings()
        let dictionary = PersonalDictionary { engine }
        XCTAssertEqual(dictionary.entries, [])
        XCTAssertTrue(dictionary.store(key: " HI ", text: " 我 ", action: .chinese))
        XCTAssertEqual(dictionary.entries, [CandidatePreference(key: "hi", text: "我", action: .chinese)])
        XCTAssertTrue(dictionary.store(key: "hi", text: "的", action: .boost))
        XCTAssertEqual(dictionary.entries.count, 2)
        // Changing which candidate is pinned takes it off the old one.
        XCTAssertTrue(dictionary.store(key: "hi", text: "的", action: .always))
        XCTAssertEqual(dictionary.entries, [CandidatePreference(key: "hi", text: "的", action: .always)])
        XCTAssertTrue(dictionary.store(key: "hi", text: "的", action: .lower))
        XCTAssertEqual(dictionary.entries.first?.action, .lower)
        XCTAssertTrue(dictionary.store(key: "hi", text: "的", action: .reset))
        XCTAssertTrue(dictionary.entries.isEmpty)
        XCTAssertTrue(engine.learningCalls.isEmpty)
        XCTAssertTrue(engine.writes.isEmpty)
    }

    func testDictionaryRejectsBadCodesAndUnsafeTextButKeepsUnicode() {
        let dictionary = PersonalDictionary { MemoryEngineSettings() }
        for code in ["", "-", "-a", "a b", "我", "１２３", "ab1", "K", String(repeating: "a", count: 65)] {
            XCTAssertFalse(dictionary.store(key: code, text: "我", action: .always), code)
        }
        for text in ["", "  ", "新\n行", "ab\tc", "ab\u{2028}c", "a\0b", String(repeating: "我", count: 129)] {
            XCTAssertFalse(dictionary.store(key: "hi", text: text, action: .boost))
        }
        let engine = MemoryEngineSettings()
        let valid = PersonalDictionary { engine }
        XCTAssertTrue(valid.store(key: "ko-hi-", text: "コーヒー ☕️", action: .always))
        XCTAssertTrue(valid.store(key: String(repeating: "A", count: 64),
                                  text: String(repeating: "我", count: 128), action: .chinese))
        XCTAssertTrue(valid.store(key: "emoji", text: "👨‍👩‍👧", action: .boost))
        XCTAssertEqual(valid.entries.count, 3)
    }

    func testSuggestedCodesFoldLatinNamesAndSaveOriginalSpelling() {
        let engine = MemoryEngineSettings()
        let dictionary = PersonalDictionary { engine }
        let name = "A. Lange & Söhne"
        XCTAssertEqual(PersonalDictionary.suggestedCode(for: name), "alangesohne")
        XCTAssertEqual(PersonalDictionary.suggestedCode(for: "J. K. Rowling"), "jkrowling")
        XCTAssertEqual(PersonalDictionary.suggestedCode(for: "São Paulo"), "saopaulo")
        XCTAssertEqual(PersonalDictionary.suggestedCode(for: "Karlstraße"), "karlstrasse")
        XCTAssertEqual(PersonalDictionary.suggestedCode(for: "L’Œuvre"), "loeuvre")
        XCTAssertEqual(PersonalDictionary.suggestedCode(for: "Co\u{0302}te d’Azur"), "cotedazur")
        XCTAssertTrue(dictionary.store(key: "", text: name, action: .always))
        XCTAssertEqual(dictionary.entries, [CandidatePreference(key: "alangesohne", text: name, action: .always)])
        XCTAssertTrue(dictionary.store(key: "aLange", text: name, action: .boost))
        XCTAssertEqual(dictionary.entries.map(\.key), ["alange", "alangesohne"])
        XCTAssertTrue(dictionary.entries.allSatisfy { $0.text == name })
    }

    func testSuggestedCodesDoNotDropNumbersOrNonLatinTextOrBypassManualValidation() {
        let engine = MemoryEngineSettings()
        let dictionary = PersonalDictionary { engine }
        for phrase in ["", "-.&", "Sony 索尼", "三菱 Motors", "AΣ", "ABC한글", "Watch 2",
                       "A\nLange", "Paris ☕️", String(repeating: "a", count: 65)] {
            XCTAssertNil(PersonalDictionary.suggestedCode(for: phrase), phrase)
            XCTAssertFalse(dictionary.store(key: "", text: phrase, action: .chinese))
        }
        for key in ["a&b", "Café", "-key", "A B", "ab1"] {
            XCTAssertFalse(dictionary.store(key: key, text: "A. Lange & Söhne", action: .always))
        }
        XCTAssertTrue(dictionary.entries.isEmpty)
        XCTAssertTrue(dictionary.store(key: "sony", text: "Sony 索尼", action: .always))
    }

    func testSearchByTextAndCodeExportIncludesAllEntriesAndNoHistory() throws {
        let engine = MemoryEngineSettings(["secret": "never-export"])
        let dictionary = PersonalDictionary { engine }
        XCTAssertTrue(dictionary.store(key: "nihongo", text: "日本語", action: .boost))
        XCTAssertTrue(dictionary.store(key: "app", text: "App Store", action: .always))
        XCTAssertTrue(dictionary.store(key: "hi", text: "我", action: .chinese))
        XCTAssertEqual(dictionary.filtered("  GO  ").map(\.text), ["日本語"])
        XCTAssertEqual(dictionary.filtered("日本").map(\.text), ["日本語"])
        XCTAssertEqual(dictionary.filtered("app store").map(\.key), ["app"])
        XCTAssertEqual(dictionary.filtered("").map(\.key), ["app", "hi", "nihongo"])
        XCTAssertEqual(dictionary.filtered("xyz"), [])
        let data = try dictionary.exportData()
        XCTAssertEqual(try JSONDecoder().decode([CandidatePreference].self, from: data), dictionary.entries)
        XCTAssertFalse(String(decoding: data, as: UTF8.self).contains("never-export"))
        XCTAssertTrue(engine.learningCalls.isEmpty)
    }

    func testDictionaryDoesNotPretendAFailedEditSucceeded() {
        let engine = MemoryEngineSettings()
        let dictionary = PersonalDictionary { engine }
        XCTAssertTrue(dictionary.store(key: "hi", text: "我", action: .chinese))
        engine.accepts = false
        XCTAssertFalse(dictionary.store(key: "hi", text: "我", action: .reset))
        XCTAssertEqual(dictionary.entries.first?.action, .chinese)
        XCTAssertFalse(dictionary.store(key: "hi", text: "的", action: .always))
        XCTAssertEqual(dictionary.entries.count, 1)
        engine.accepts = true
        XCTAssertFalse(dictionary.store(key: "hi", text: "我", action: .forget))
    }

    func testDictionaryRefreshesAfterRightClickAndEngineAvailabilityChange() {
        var engine: MemoryEngineSettings?
        let dictionary = PersonalDictionary { engine }
        XCTAssertFalse(dictionary.available)
        engine = MemoryEngineSettings()
        dictionary.reload()
        XCTAssertTrue(dictionary.available)
        engine?.setPreference(key: "hi", text: "我", action: .always)
        NotificationCenter.default.post(name: .hohoPreferencesChanged, object: nil)
        XCTAssertEqual(dictionary.entries.first?.text, "我")
        engine = nil
        dictionary.reload()
        XCTAssertFalse(dictionary.available)
        XCTAssertTrue(dictionary.entries.isEmpty)
    }

    func testDictionaryPageFitsTheMinimumWindowWidthInEveryLanguage() throws {
        let resources = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Resources")
        defer { Strings.table = nil }
        for language in ["en", "ja", "zh-Hant"] {
            Strings.table = Strings.load(resources: resources, language: language)
            XCTAssertNotNil(Strings.table?["settings.section.dictionary"])
            XCTAssertTrue(Strings.table?["dictionary.suggestedCode"]?.contains("%@") == true)
            XCTAssertNotNil(Strings.table?["dictionary.needsCode"])
            for action in PreferenceAction.allCases {
                XCTAssertNotNil(Strings.table?["candidate.action." + action.rawValue])
            }
            let engine = MemoryEngineSettings()
            engine.setPreference(key: String(repeating: "a", count: 64),
                                 text: String(repeating: "我", count: 128), action: .chinese)
            let content = SettingsWindowController.makeContentView(
                appearance: AppearanceModel(store: MemoryAppearanceStore()),
                typing: TypingSettingsModel { engine }, section: .dictionary)
            let window = SettingsWindowController.makeWindow(content: content, size: CGSize(width: 640, height: 560))
            window.layoutIfNeeded()
            content.layoutSubtreeIfNeeded()
            XCTAssertEqual(window.frame.width, 640, accuracy: 1, language)
            // The unconstrained SwiftUI fitting size includes the entire unwrapped phrase.
            // Check the actual rendered viewport, including its scrolling document.
            XCTAssertEqual(content.bounds.width, 640, accuracy: 1, language)
            func scrollers(_ view: NSView) -> [NSScrollView] {
                if let scroll = view as? NSScrollView { return [scroll] }
                return view.subviews.flatMap(scrollers)
            }
            let scroll = try XCTUnwrap(scrollers(content).first)
            let document = try XCTUnwrap(scroll.documentView)
            XCTAssertLessThanOrEqual(document.bounds.width, scroll.contentSize.width + 1, language)
            if let directory = ProcessInfo.processInfo.environment["HOHO_TEST_DRAWINGS"] {
                let rep = try XCTUnwrap(content.bitmapImageRepForCachingDisplay(in: content.bounds))
                content.cacheDisplay(in: content.bounds, to: rep)
                let image = try XCTUnwrap(rep.representation(using: .png, properties: [:]))
                try image.write(to: URL(fileURLWithPath: directory).appendingPathComponent("dict-min-" + language + ".png"))
            }
            XCTAssertFalse(window.isVisible)
        }
    }
}
