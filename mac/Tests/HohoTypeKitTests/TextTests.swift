import AppKit
import XCTest

@testable import HohoTypeKit

final class PreeditTextTests: XCTestCase {
    private func underline(_ string: NSAttributedString, at index: Int) -> Int? {
        string.attribute(.underlineStyle, at: index, effectiveRange: nil) as? Int
    }

    func testWholeTextIsUnderlined() {
        let string = PreeditText.attributedString(for: .init(text: "nei", caret: 3))
        XCTAssertEqual(string.string, "nei")
        for index in 0..<3 {
            XCTAssertEqual(underline(string, at: index), NSUnderlineStyle.single.rawValue)
        }
    }

    func testFocusedSegmentIsThicker() {
        let preedit = EngineReply.Preedit(
            text: "にほんごを", caret: 5,
            segments: [
                .init(start: 0, length: 4, focused: true), .init(start: 4, length: 1, focused: false),
            ])
        let string = PreeditText.attributedString(for: preedit)
        XCTAssertEqual(underline(string, at: 0), NSUnderlineStyle.thick.rawValue)
        XCTAssertEqual(underline(string, at: 3), NSUnderlineStyle.thick.rawValue)
        XCTAssertEqual(underline(string, at: 4), NSUnderlineStyle.single.rawValue)
        XCTAssertEqual(string.attribute(.markedClauseSegment, at: 0, effectiveRange: nil) as? Int, 0)
        XCTAssertEqual(string.attribute(.markedClauseSegment, at: 4, effectiveRange: nil) as? Int, 1)
    }

    func testSegmentsCountScalarsNotUTF16() {
        // 😀 is one scalar and two UTF-16 units.
        let preedit = EngineReply.Preedit(
            text: "😀ab", caret: 2,
            segments: [
                .init(start: 0, length: 1, focused: false), .init(start: 1, length: 2, focused: true),
            ])
        let string = PreeditText.attributedString(for: preedit)
        XCTAssertEqual(underline(string, at: 1), NSUnderlineStyle.single.rawValue)
        XCTAssertEqual(underline(string, at: 2), NSUnderlineStyle.thick.rawValue)
        XCTAssertEqual(PreeditText.selectionRange(for: preedit), NSRange(location: 3, length: 0))
        XCTAssertEqual(PreeditText.anchorIndex(for: preedit), 2)
    }

    func testAnchorIsTheStartWithoutAFocusedSegment() {
        XCTAssertEqual(PreeditText.anchorIndex(for: .init(text: "nei", caret: 3)), 0)
    }
}

final class CaretContextTests: XCTestCase {
    func testReadsTheTextBeforeTheCaret() {
        let client = FakeTextClient("Hello. ")
        let context = CaretContext.read(from: client, markedCaretOffset: nil, afterOwnCommit: false)
        XCTAssertEqual(context, CaretContext(location: 7, before: "Hello. "))
        XCTAssertEqual(context?.engineText, "Hello. ")
    }

    func testStopsBeforeTheTextBeingTyped() {
        let client = FakeTextClient("你好")
        client.setMarkedText(
            NSAttributedString(string: "nei"), selectionRange: NSRange(location: 3, length: 0),
            replacementRange: notFoundRange)
        let context = CaretContext.read(from: client, markedCaretOffset: 3, afterOwnCommit: false)
        XCTAssertEqual(context, CaretContext(location: 2, before: "你好"))
    }

    func testAppThatDoesNotReportTheTextBeingTyped() {
        // The caret is after 你好 plus three letters being typed, and the app
        // gives no marked range.
        let client = FakeTextClient("你好nei")
        let context = CaretContext.read(from: client, markedCaretOffset: 3, afterOwnCommit: false)
        XCTAssertEqual(context, CaretContext(location: 2, before: "你好"))
    }

    func testEngineGetsTheLast64Scalars() {
        let client = FakeTextClient(String(repeating: "字", count: 100) + "😀")
        let context = CaretContext.read(from: client, markedCaretOffset: nil, afterOwnCommit: false)
        XCTAssertEqual(context?.engineText.unicodeScalars.count, 64)
        XCTAssertEqual(context?.engineText.last, "😀")
    }

    func testASplitSurrogatePairIsDropped() {
        // 160 UTF-16 units before the caret start in the middle of the first emoji.
        let client = FakeTextClient("😀" + String(repeating: "a", count: 159))
        let context = CaretContext.read(from: client, markedCaretOffset: nil, afterOwnCommit: false)
        XCTAssertEqual(context?.before, String(repeating: "a", count: 159))
    }

    func testEmptyDocumentIsAnEmptyString() {
        let context = CaretContext.read(from: FakeTextClient(), markedCaretOffset: nil, afterOwnCommit: false)
        XCTAssertEqual(context, CaretContext(location: 0, before: ""))
    }

    func testAppsThatDoNotTell() {
        let client = FakeTextClient("abc")
        client.reportsCaret = false
        XCTAssertNil(CaretContext.read(from: client, markedCaretOffset: nil, afterOwnCommit: false))
    }

    func testCaretAtZeroRightAfterInsertingIsNotBelieved() {
        let client = FakeTextClient("abc")
        client.staleSelection = NSRange(location: 0, length: 0)
        XCTAssertNil(CaretContext.read(from: client, markedCaretOffset: nil, afterOwnCommit: true))
    }
}

final class DeleteBeforeTests: XCTestCase {
    private func context(_ before: String) -> CaretContext {
        CaretContext(location: (before as NSString).length, before: before)
    }

    func testReplacesTheRangeBeforeTheCaret() {
        let plan = DeleteBefore.plan(
            scalars: 2, context: context("我話你好"), ownTail: "你好", canPostKeys: true)
        XCTAssertEqual(plan, .replace(NSRange(location: 2, length: 2)))
    }

    func testCountsUTF16ForCharactersOutsideTheBMP() {
        let plan = DeleteBefore.plan(
            scalars: 2, context: context("a😀b"), ownTail: "😀b", canPostKeys: false)
        XCTAssertEqual(plan, .replace(NSRange(location: 1, length: 3)))
    }

    func testTrustsTheAppWhenTheShellHasNoRecord() {
        let plan = DeleteBefore.plan(
            scalars: 1, context: context("abc"), ownTail: "", canPostKeys: false)
        XCTAssertEqual(plan, .replace(NSRange(location: 2, length: 1)))
    }

    func testAStaleCaretFallsBackToKeys() {
        // The app still shows the text from before the commit.
        let plan = DeleteBefore.plan(
            scalars: 2, context: context("我話"), ownTail: "你好", canPostKeys: true)
        XCTAssertEqual(plan, .backspaces(2))
    }

    func testNoCaretUsesKeysCountedInCharacters() {
        // A flag is two scalars and one Backspace.
        let plan = DeleteBefore.plan(scalars: 2, context: nil, ownTail: "🇭🇰", canPostKeys: true)
        XCTAssertEqual(plan, .backspaces(1))
    }

    func testChromiumBrowsersEditLate() {
        for app in ["com.google.Chrome", "com.google.Chrome.canary", "com.microsoft.edgemac",
                    "com.brave.Browser", "company.thebrowser.Browser"] {
            XCTAssertTrue(DeleteBefore.editsLate(appIdentifier: app), app)
        }
        for app in ["com.apple.Safari", "com.apple.TextEdit", "com.anthropic.claudefordesktop"] {
            XCTAssertFalse(DeleteBefore.editsLate(appIdentifier: app), app)
        }
        XCTAssertFalse(DeleteBefore.editsLate(appIdentifier: nil))
    }

    func testNoCaretAndNoRecordSendsOneKeyPerScalar() {
        XCTAssertEqual(
            DeleteBefore.plan(scalars: 3, context: nil, ownTail: "", canPostKeys: true), .backspaces(3))
    }

    func testNothingCanBeDoneWithoutCaretOrKeys() {
        XCTAssertEqual(
            DeleteBefore.plan(scalars: 2, context: nil, ownTail: "你好", canPostKeys: false), .skip)
    }

    func testDocumentShorterThanTheRequest() {
        let plan = DeleteBefore.plan(scalars: 5, context: context("ab"), ownTail: "", canPostKeys: false)
        XCTAssertEqual(plan, .replace(NSRange(location: 0, length: 2)))
    }

    func testZeroIsNothing() {
        XCTAssertEqual(
            DeleteBefore.plan(scalars: 0, context: context("ab"), ownTail: "ab", canPostKeys: true), .skip)
    }
}
