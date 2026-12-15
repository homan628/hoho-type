import AppKit
import SwiftUI
import XCTest

@testable import HohoTypeKit

final class DailySettingsTests: XCTestCase {
    func testSnippetValidationPreservesMultilineContentAndBuiltInOverrides() {
        let engine = MemoryEngineSettings()
        let model = TypingSettingsModel { engine }
        let text = "Sent {date} at {time}\nRegards,\n香港"
        for key in ["", ";", ";;name", "-abc", "123", "a b", String(repeating: "a", count: 33)] {
            XCTAssertNil(SnippetEditor.key(key), key)
        }
        XCTAssertEqual(SnippetEditor.key("  ;SIG "), "sig")
        XCTAssertFalse(SnippetEditor.validText("  "))
        XCTAssertFalse(SnippetEditor.validText("name\u{00}"))
        XCTAssertFalse(SnippetEditor.validText(String(repeating: "字", count: 4097)))
        XCTAssertTrue(SnippetEditor.validText(String(repeating: "字", count: 4096)))
        XCTAssertTrue(SnippetEditor.validText(text))
        let editor = SnippetEditor { model.dailyAccess }
        XCTAssertTrue(editor.save(key: ";SIG", text: text))
        XCTAssertEqual(engine.snippets(), [QuickPhrase(key: "sig", text: text)])
        XCTAssertFalse(editor.save(key: "sig", text: ""), "A blank editor must never delete a phrase")
        XCTAssertFalse(editor.save(key: "sig", text: "other"), "A duplicate must be edited explicitly")
        XCTAssertTrue(editor.save(key: "sig", text: "updated", replacing: "sig"))
        XCTAssertFalse(editor.save(key: "else", text: "renamed", replacing: "sig"))
        XCTAssertTrue(editor.save(key: "date", text: "今天 {date}"))
        XCTAssertTrue(editor.remove(key: "date"))
        XCTAssertEqual(editor.entries, [QuickPhrase(key: "sig", text: "updated")])
        engine.accepts = false
        XCTAssertFalse(editor.remove(key: "sig"))
        XCTAssertEqual(editor.entries.count, 1)
        XCTAssertTrue(engine.writes.isEmpty)
    }

    func testLearningLookupOnlyReadsTheRequestedCodeAndResetKeepsOtherCodes() throws {
        let engine = MemoryEngineSettings()
        let word = LearnedEntry(text: "我", count: 8, streak: 2, day: "2026-12-14", reason: "streak", score: 16)
        let phrase = LearnedEntry(text: "我是", count: 3, streak: 0, day: "", reason: "leader", score: 3)
        engine.learned = ["hi": [word], "hiao": [phrase]]
        XCTAssertTrue(engine.setPreference(key: "hi", text: "我", action: .chinese))
        let lookup = LearningLookup { engine }
        XCTAssertNil(lookup.code)
        XCTAssertFalse(lookup.search("  "))
        XCTAssertEqual(LearningLookup.normalize("Xi'an"), "xi'an")
        XCTAssertNil(LearningLookup.normalize("a b"))
        XCTAssertNil(LearningLookup.normalize(String(repeating: "a", count: 65)))
        XCTAssertTrue(lookup.search(" Hi "))
        XCTAssertEqual(lookup.code, "hi")
        XCTAssertEqual(lookup.entries, [word])
        engine.accepts = false
        XCTAssertFalse(lookup.reset("hi"))
        XCTAssertEqual(lookup.entries, [word])
        engine.accepts = true
        XCTAssertFalse(lookup.reset("hiao"))
        XCTAssertTrue(lookup.reset("hi"))
        XCTAssertEqual(lookup.entries, [])
        XCTAssertEqual(engine.preferences()?.first?.text, "我")
        XCTAssertTrue(lookup.search("hiao"))
        XCTAssertEqual(lookup.entries, [phrase])
        XCTAssertNil(engine.learned["hi"])
    }

    func testTranslationSourceIsOptionalAndDisplayedWithTheOriginalWord() throws {
        let payload = #"""
        [
          {"text":"入力","count":2,"streak":2,"day":"","reason":"streak","score":4,"translationSource":"input"},
          {"text":"入力","count":1,"streak":1,"day":"","reason":"frequency","score":1}
        ]
        """#
        let rows = try JSONDecoder().decode([LearnedEntry].self, from: Data(payload.utf8))
        XCTAssertEqual(rows[0].translationSource, "input")
        XCTAssertEqual(rows[0].displayText, "input → 入力")
        XCTAssertNil(rows[1].translationSource)
        XCTAssertEqual(rows[1].displayText, "入力")
    }

    func testAdditionalScreensAtMinimumWidthAndTranslationKeys() throws {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("Resources")
        let saved = Strings.table
        defer { Strings.table = saved }
        for locale in ["zh-Hant", "en", "ja"] {
            let table = try XCTUnwrap(Strings.load(resources: root, language: locale))
            Strings.table = table
            let translation = locale == "en" ? "translation" : locale == "ja" ? "翻訳" : "翻譯"
            XCTAssertTrue(table["learning.reset.detail", default: ""].contains(translation), locale)
            for key in ["settings.fuzzy", "settings.translation.manual", "settings.translation.follow",
                        "settings.advanced", "settings.script.taiwan", "settings.pairedPunctuation",
                        "settings.smartAlphanumeric", "snippet.title", "learning.lookup", "candidate.pin"] {
                XCTAssertFalse(table[key, default: ""].isEmpty, key)
            }
            for reason in ["locked", "leader", "streak", "frequency", "recent", "correction", "context", "learned"] {
                XCTAssertNotNil(table["learning.reason." + reason])
            }
            let engine = MemoryEngineSettings([
                "readings": ["japanese": false], "right_shift": "english", "left_shift": "english",
                "translation": "follow",
            ])
            engine.setSnippet(key: "sig", text: "Regards,\nHoho\n{date}")
            let model = TypingSettingsModel { engine }
            for section in [SettingsSection.typing, .learning, .languages] {
                let content = SettingsWindowController.makeContentView(
                    appearance: AppearanceModel(store: MemoryAppearanceStore()), typing: model, section: section)
                try check(content, name: section.rawValue + "-" + locale)
            }
            let shortcuts = DictionarySettingsView(model: model, showShortcuts: true)
            try check(wrapped(shortcuts), name: "quick-" + locale)

            let lookup = LearningLookup { engine }
            engine.learned = ["hi": [
                LearnedEntry(text: "我", count: 12, streak: 4, day: "2026-12-14", reason: "streak", score: 48),
                LearnedEntry(text: "I", count: 1, streak: 1, day: "", reason: "frequency", score: 1, translationSource: "我"),
                LearnedEntry(text: "的", count: 20, streak: 0, day: "2026-12-13", reason: "frequency", score: 20),
            ]]
            XCTAssertTrue(lookup.search("hi"))
            try check(wrapped(LearningLookupView(lookup: lookup)), name: "rows-" + locale)
        }
    }

    private func wrapped<Content: View>(_ body: Content) -> NSView {
        NSHostingView(rootView:
            VStack(spacing: 0) {
                Hairline()
                ScrollView {
                    body.padding(24).frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .background(Role.bg).padding(12).background(Role.frame))
    }

    private func check(_ content: NSView, name: String) throws {
        let window = SettingsWindowController.makeWindow(content: content, size: CGSize(width: 640, height: 560))
        window.layoutIfNeeded()
        content.layoutSubtreeIfNeeded()
        func outerScroll(_ view: NSView) -> NSScrollView? {
            if let scroll = view as? NSScrollView { return scroll }
            return view.subviews.compactMap(outerScroll).first
        }
        let scroll = try XCTUnwrap(outerScroll(content))
        let document = try XCTUnwrap(scroll.documentView)
        XCTAssertLessThanOrEqual(document.bounds.width, scroll.contentSize.width + 1, name)
        if let directory = ProcessInfo.processInfo.environment["HOHO_TEST_DRAWINGS"] {
            let rep = try XCTUnwrap(content.bitmapImageRepForCachingDisplay(in: content.bounds))
            content.cacheDisplay(in: content.bounds, to: rep)
            let image = try XCTUnwrap(rep.representation(using: .png, properties: [:]))
            try image.write(to: URL(fileURLWithPath: directory).appendingPathComponent("daily-" + name + ".png"))
        }
        XCTAssertFalse(window.isVisible)
    }
}
