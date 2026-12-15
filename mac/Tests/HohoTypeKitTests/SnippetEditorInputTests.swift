import XCTest

@testable import HohoTypeKit

final class SnippetEditorInputTests: XCTestCase {
    func testBothSemicolonsStoreOneLowercaseKey() {
        let engine = MemoryEngineSettings()
        let model = TypingSettingsModel { engine }
        let editor = SnippetEditor { model.dailyAccess }
        let value = "回覆\n{date} {time}"
        XCTAssertTrue(editor.save(key: " ；SIG ", text: value))
        XCTAssertEqual(engine.snippets(), [QuickPhrase(key: "sig", text: value)])
        XCTAssertFalse(editor.save(key: ";sig", text: "已有"))
        XCTAssertTrue(editor.save(key: "；SIG", text: "更新", replacing: "sig"))
        XCTAssertEqual(editor.entries, [QuickPhrase(key: "sig", text: "更新")])
        XCTAssertNil(SnippetEditor.key("；；sig"))
        XCTAssertNil(SnippetEditor.key("；"))
    }
}
