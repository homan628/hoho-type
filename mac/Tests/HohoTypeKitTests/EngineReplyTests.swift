import XCTest

@testable import HohoTypeKit

final class EngineReplyTests: XCTestCase {
    private func parse(_ json: String) -> EngineReply? {
        EngineReply.parse(Data(json.utf8))
    }

    func testTheOneReadingMixedTypingUses() throws {
        let mixed = #"{"handled":true,"mode":"mixed","punctuation":"half""#
        XCTAssertEqual(try XCTUnwrap(parse(mixed + #","only":"quick"}"#)).only, .quick)
        XCTAssertEqual(try XCTUnwrap(parse(mixed + #","only":"cangjie"}"#)).only, .cangjie)
        XCTAssertEqual(try XCTUnwrap(parse(mixed + #","only":"jyutping"}"#)).only, .jyutping)
        XCTAssertEqual(try XCTUnwrap(parse(mixed + #","only":"pinyin"}"#)).only, .pinyin)
        XCTAssertNil(try XCTUnwrap(parse(mixed + "}")).only)
        XCTAssertNil(try XCTUnwrap(parse(mixed + #","only":"korean"}"#)).only, "unknown names are left out")
        XCTAssertNil(try XCTUnwrap(parse(mixed + #","only":"english"}"#)).only, "English words only is gone")
        XCTAssertNil(try XCTUnwrap(parse(mixed + #","only":"japanese"}"#)).only)
        XCTAssertNil(try XCTUnwrap(parse(mixed + #","only":3}"#)).only)
    }

    func testTheWakeTheEngineAsksFor() throws {
        XCTAssertEqual(try XCTUnwrap(parse(#"{"handled":false,"wake_ms":150}"#)).wakeMs, 150)
        XCTAssertNil(try XCTUnwrap(parse(#"{"handled":false}"#)).wakeMs)
        XCTAssertNil(try XCTUnwrap(parse(#"{"handled":false,"wake_ms":-5}"#)).wakeMs)
        XCTAssertNil(try XCTUnwrap(parse(#"{"handled":false,"wake_ms":true}"#)).wakeMs)
        XCTAssertEqual(
            try XCTUnwrap(parse(#"{"handled":false,"wake_ms":99999999}"#)).wakeMs,
            EngineReply.wakeLimitMs)
    }

    func testFullAnswerFromTheHeader() throws {
        let reply = try XCTUnwrap(parse("""
            {
              "handled": true,
              "delete_before": 2,
              "commit": "text",
              "preedit": {
                "text": "nihongo",
                "caret": 7,
                "segments": [ { "start": 0, "length": 7, "focused": true } ]
              },
              "candidates": [ { "label": "1", "text": "日本語", "note": "日" } ],
              "highlighted": 0,
              "page": 0,
              "page_count": 3,
              "mode": "mixed"
            }
            """))
        XCTAssertTrue(reply.handled)
        XCTAssertEqual(reply.deleteBefore, 2)
        XCTAssertEqual(reply.commit, "text")
        XCTAssertEqual(
            reply.preedit,
            .init(text: "nihongo", caret: 7, segments: [.init(start: 0, length: 7, focused: true)]))
        XCTAssertEqual(reply.candidates, [.init(label: "1", text: "日本語", note: "日")])
        XCTAssertEqual(reply.highlighted, 0)
        XCTAssertEqual(reply.page, 0)
        XCTAssertEqual(reply.pageCount, 3)
        XCTAssertEqual(reply.mode, .mixed)
    }

    func testOptionalFieldsAbsent() throws {
        let reply = try XCTUnwrap(parse(#"{"handled":false,"mode":"english"}"#))
        XCTAssertFalse(reply.handled)
        XCTAssertEqual(reply.deleteBefore, 0)
        XCTAssertNil(reply.commit)
        XCTAssertNil(reply.preedit)
        XCTAssertTrue(reply.candidates.isEmpty)
        XCTAssertNil(reply.highlighted)
        XCTAssertEqual(reply.pageCount, 1)
        XCTAssertEqual(reply.mode, .english)
    }

    func testAllModes() {
        XCTAssertEqual(parse(#"{"mode":"mixed"}"#)?.mode, .mixed)
        XCTAssertEqual(parse(#"{"mode":"english"}"#)?.mode, .english)
        XCTAssertNil(parse(#"{"mode":"japanese"}"#)?.mode, "Japanese only is gone")
        XCTAssertNil(parse(#"{"mode":"korean"}"#)?.mode)
    }

    func testNotJSONIsRejected() {
        XCTAssertNil(parse(""))
        XCTAssertNil(parse("handled"))
        XCTAssertNil(parse("[1,2]"))
        XCTAssertNil(parse(#"{"handled":"#))
    }

    func testOutOfRangeValuesAreMadeSafe() throws {
        let reply = try XCTUnwrap(parse("""
            {"handled":true,"delete_before":100000,
             "preedit":{"text":"ab😀","caret":99,
               "segments":[{"start":1,"length":50,"focused":true},{"start":7,"length":1},
                           {"start":-1,"length":1},{"start":0,"length":0}]},
             "candidates":[{"text":"x"},{"label":"2"},"junk"],
             "highlighted":5,"page":9,"page_count":2}
            """))
        XCTAssertEqual(reply.deleteBefore, EngineReply.deleteBeforeLimit)
        XCTAssertEqual(reply.preedit?.caret, 3)
        XCTAssertEqual(reply.preedit?.segments, [.init(start: 1, length: 2, focused: true)])
        XCTAssertEqual(reply.candidates, [.init(label: "", text: "x", note: "")])
        XCTAssertNil(reply.highlighted)
        XCTAssertEqual(reply.page, 1)
    }

    func testNegativeAndWrongTypes() throws {
        let reply = try XCTUnwrap(parse(
            #"{"handled":1,"delete_before":-3,"commit":"","preedit":{"text":""},"page_count":0,"highlighted":true}"#))
        XCTAssertEqual(reply.deleteBefore, 0)
        XCTAssertNil(reply.commit)
        XCTAssertNil(reply.preedit)
        XCTAssertEqual(reply.pageCount, 1)
        XCTAssertNil(reply.highlighted)
    }

    func testCaretDefaultsToTheEnd() throws {
        let reply = try XCTUnwrap(parse(#"{"preedit":{"text":"nei"}}"#))
        XCTAssertEqual(reply.preedit?.caret, 3)
    }
}
