import XCTest
@testable import HohoTypeKit

final class ChineseConversionTests: XCTestCase {
    func testStaleTextSelectionOrCompositionNeverOverwritesTheField() throws {
        for change in 0...3 {
            let client = FakeTextClient("頭髮")
            let edit = try XCTUnwrap(ChineseConversion.prepare(in: client, previous: nil) { _ in "头发" })
            switch change {
            case 0: client.text.setString("資料")
            case 1: client.selection = NSRange(location: 1, length: 0)
            case 2: client.selection = NSRange(location: 0, length: 2)
            default: client.marked = NSRange(location: 0, length: 2)
            }
            XCTAssertFalse(edit.apply(to: client))
            XCTAssertTrue(client.calls.isEmpty)
        }
    }

    func testMultilineSelectionPreservesEmojiPunctuationAndSurroundingText() throws {
        let client = FakeTextClient("左🙂資料\n頭髮❤️右")
        client.selection = (client.string as NSString).range(of: "資料\n頭髮")
        let edit = try XCTUnwrap(ChineseConversion.prepare(in: client, previous: nil) { input in
            XCTAssertEqual(input, "資料\n頭髮")
            return "资料\n头发"
        })
        XCTAssertTrue(edit.apply(to: client))
        XCTAssertEqual(client.string, "左🙂资料\n头发❤️右")
        let restore = try XCTUnwrap(ChineseConversion.prepare(in: client, previous: edit) { _ in
            XCTFail("reverse should restore the original text")
            return nil
        })
        XCTAssertTrue(restore.apply(to: client))
        XCTAssertEqual(client.string, "左🙂資料\n頭髮❤️右")
    }

    func testRefusesObjectsInvalidRangesOrAnUnboundedPartialLine() {
        for input in ["", "前文\n", "字\u{fffc}", "字\u{fffd}", "字\u{0}", String(repeating: "發", count: 16385)] {
            let client = FakeTextClient(input)
            XCTAssertNil(ChineseConversion.prepare(in: client, previous: nil) { _ in "replacement" })
        }
        for range in [notFoundRange, NSRange(location: -1, length: 1),
                      NSRange(location: 0, length: NSNotFound), NSRange(location: 10, length: 2)] {
            let client = FakeTextClient("字")
            client.staleSelection = range
            XCTAssertNil(ChineseConversion.prepare(in: client, previous: nil) { _ in "replacement" })
        }
    }

    func testAChangedSelectionIsNotRestoredIntoNewText() throws {
        let client = FakeTextClient("頭髮")
        let first = try XCTUnwrap(ChineseConversion.prepare(in: client, previous: nil) { _ in "头发" })
        XCTAssertTrue(first.apply(to: client))
        client.text.setString("資料")
        let restore = try XCTUnwrap(ChineseConversion.prepare(in: client, previous: first) { _ in nil })
        XCTAssertFalse(restore.apply(to: client))
        XCTAssertEqual(client.string, "資料")
    }
}
