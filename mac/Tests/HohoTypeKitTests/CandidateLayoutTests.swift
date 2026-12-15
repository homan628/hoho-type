import AppKit
import XCTest

@testable import HohoTypeKit

final class CandidateLayoutTests: XCTestCase {
    /// Every character is 10 wide; heights differ by role.
    private func measure(_ string: String, _ role: CandidateTextRole) -> CGSize {
        let height: CGFloat
        switch role {
        case .label: height = 14
        case .text, .selectedText: height = 20
        case .note: height = 14
        case .page, .input: height = 12
        }
        return CGSize(width: CGFloat(string.count) * 10, height: height)
    }

    private let metrics = CandidateMetrics()

    private func layout(_ list: CandidateList) -> CandidateLayout {
        CandidateLayout.compute(list: list, metrics: metrics, measure: measure)
    }

    func testRowsStackFromTheTop() {
        let result = layout(CandidateList(items: [
            .init(label: "1", text: "一二"), .init(label: "2", text: "三"),
        ]))
        XCTAssertEqual(result.rows.count, 2)
        XCTAssertEqual(result.rows[0].frame.minY, metrics.inset)
        XCTAssertEqual(result.rows[1].frame.minY, metrics.inset + metrics.rowHeight)
        XCTAssertEqual(result.size.height, 2 * metrics.inset + 2 * metrics.rowHeight)
        XCTAssertNil(result.footer)
    }

    func testTheLettersGetTheBottomLineEvenOnOnePage() throws {
        let result = layout(CandidateList(
            items: [.init(label: "1", text: "日本語")], pageCount: 1, input: "nihongo"))
        XCTAssertNil(result.footer)
        let letters = try XCTUnwrap(result.input)
        XCTAssertEqual(letters.minX, metrics.inset + metrics.footerPadding)
        XCTAssertEqual(letters.width, 70)
        XCTAssertGreaterThanOrEqual(letters.minY, metrics.inset + metrics.rowHeight)
        XCTAssertEqual(
            result.size.height,
            2 * metrics.inset + metrics.rowHeight + metrics.footerGap + metrics.footerHeight)
    }

    func testTheLettersAndPageNumberShareTheLine() throws {
        let result = layout(CandidateList(
            items: [.init(label: "1", text: "日")], page: 0, pageCount: 3, input: "mukgqnjdainchujnuu"))
        let letters = try XCTUnwrap(result.input)
        let page = try XCTUnwrap(result.footer)
        XCTAssertEqual(letters.midY, page.midY, accuracy: 1)
        XCTAssertLessThanOrEqual(letters.maxX + metrics.footerItemGap, page.minX)
        XCTAssertLessThanOrEqual(page.maxX, result.size.width - metrics.inset)
    }

    func testNoLettersWhenTheTextShowsThem() {
        let result = layout(CandidateList(items: [.init(label: "1", text: "日")]))
        XCTAssertNil(result.input)
        XCTAssertNil(result.rule)
    }

    func testWidthFollowsTheWidestCandidate() {
        let result = layout(CandidateList(items: [
            .init(label: "1", text: "一二三四五六七八"), .init(label: "2", text: "三"),
        ]))
        // inset + padding + label 10 + gap + text 80 + padding + inset
        let expected = 2 * metrics.inset + metrics.rowPaddingLeading + metrics.rowPaddingTrailing + 10
            + metrics.labelGap + 80
        XCTAssertEqual(result.size.width, expected)
        XCTAssertEqual(result.rows[0].frame.width, expected - 2 * metrics.inset)
        XCTAssertEqual(result.rows[1].text.width, 10)
    }

    func testNotesLineUpAtTheRightAfterTheWidestCandidate() throws {
        let result = layout(CandidateList(items: [
            .init(label: "1", text: "一二三", note: "粵"), .init(label: "2", text: "四"),
            .init(label: "3", text: "五", note: "拼音"),
        ]))
        let first = try XCTUnwrap(result.rows[0].note)
        let third = try XCTUnwrap(result.rows[2].note)
        XCTAssertNil(result.rows[1].note)
        XCTAssertEqual(first.maxX, third.maxX)
        XCTAssertEqual(first.maxX, result.rows[0].frame.maxX - metrics.rowPaddingTrailing)
        // The widest note starts the least gap after the widest candidate.
        XCTAssertEqual(third.minX, result.rows[0].text.minX + 30 + metrics.noteGap)
        XCTAssertEqual(
            result.size.width,
            2 * metrics.inset + metrics.rowPaddingLeading + metrics.rowPaddingTrailing + 10
                + metrics.labelGap + 30 + metrics.noteGap + 20)
    }

    func testTextIsCentredInItsRow() {
        let result = layout(CandidateList(items: [.init(label: "1", text: "一")]))
        let row = result.rows[0]
        XCTAssertEqual(row.text.midY, row.frame.midY, accuracy: 0.5)
        XCTAssertEqual(row.label.midY, row.frame.midY, accuracy: 0.5)
    }

    func testFooterOnlyWithSeveralPages() throws {
        let items = [EngineReply.Candidate(label: "1", text: "一二三四五六")]
        XCTAssertNil(layout(CandidateList(items: items, page: 0, pageCount: 1)).footer)

        let result = layout(CandidateList(items: items, page: 1, pageCount: 3))
        let footer = try XCTUnwrap(result.footer)
        let rule = try XCTUnwrap(result.rule)
        // A 1px rule across the card 4 under the last row, the page under it.
        XCTAssertEqual(rule.minY, metrics.inset + metrics.rowHeight + metrics.footerGap)
        XCTAssertEqual(rule.height, 1)
        XCTAssertEqual(rule.width, result.rows[0].frame.width)
        XCTAssertGreaterThan(footer.minY, rule.maxY)
        XCTAssertLessThanOrEqual(footer.maxY, rule.minY + metrics.footerHeight)
        XCTAssertEqual(
            result.size.height,
            2 * metrics.inset + metrics.rowHeight + metrics.footerGap + metrics.footerHeight)
        XCTAssertEqual(footer.maxX, result.rows[0].frame.maxX - metrics.footerPadding)
        XCTAssertEqual(CandidateLayout.pageText(page: 1, pageCount: 3), "2 / 3")
    }

    func testLongCandidatesAreCapped() {
        let result = layout(CandidateList(items: [
            .init(label: "1", text: String(repeating: "長", count: 100)),
        ]))
        XCTAssertEqual(result.rows[0].text.width, metrics.maximumTextWidth)
    }

    func testMinimumWidth() {
        let result = layout(CandidateList(items: [.init(label: "", text: "a")]))
        XCTAssertEqual(result.size.width, metrics.minimumWidth)
    }

    func testClickFindsTheRow() {
        let result = layout(CandidateList(items: [
            .init(label: "1", text: "一"), .init(label: "2", text: "二"), .init(label: "3", text: "三"),
        ]))
        XCTAssertEqual(result.rowIndex(at: CGPoint(x: 20, y: metrics.inset + 1)), 0)
        XCTAssertEqual(result.rowIndex(at: CGPoint(x: 20, y: metrics.inset + metrics.rowHeight * 2.5)), 2)
        XCTAssertNil(result.rowIndex(at: CGPoint(x: 20, y: 1)))
        XCTAssertNil(result.rowIndex(at: CGPoint(x: 20, y: result.size.height + 5)))
    }

    func testRealFontsGiveAUsableSize() {
        let view = CandidateView()
        let size = view.update(CandidateList(
            items: [.init(label: "1", text: "日本語", note: "日文"), .init(label: "2", text: "にほんご")],
            highlighted: 0, page: 0, pageCount: 2))
        XCTAssertGreaterThan(size.width, 80)
        let metrics = CandidateMetrics()
        XCTAssertEqual(
            size.height, 2 * metrics.inset + 2 * metrics.rowHeight + metrics.footerGap + metrics.footerHeight)
        XCTAssertEqual(view.frame.size, size)
    }

    func testClickCallsBackWithTheRow() throws {
        let view = CandidateView()
        view.update(CandidateList(items: [
            .init(label: "1", text: "一"), .init(label: "2", text: "二"),
        ]))
        var chosen: Int?
        view.onChoose = { chosen = $0 }
        // The view is flipped: row 1 starts 38 points from the top.
        let point = NSPoint(x: 20, y: view.frame.height - 40)
        let down = try XCTUnwrap(NSEvent.mouseEvent(
            with: .leftMouseDown, location: point, modifierFlags: [], timestamp: 0, windowNumber: 0,
            context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
        let up = try XCTUnwrap(NSEvent.mouseEvent(
            with: .leftMouseUp, location: point, modifierFlags: [], timestamp: 0, windowNumber: 0,
            context: nil, eventNumber: 0, clickCount: 1, pressure: 0))
        view.mouseDown(with: down)
        view.mouseUp(with: up)
        XCTAssertEqual(chosen, 1)
    }
}

final class CandidatePanelTests: XCTestCase {
    /// The window is made but not shown.
    func testPanelNeverTakesFocusAndShowsEverywhere() {
        let panel = CandidatePanel().makePanel()
        XCTAssertTrue(panel.styleMask.contains(.nonactivatingPanel))
        XCTAssertFalse(panel.canBecomeKey)
        XCTAssertFalse(panel.canBecomeMain)
        XCTAssertFalse(panel.hidesOnDeactivate)
        XCTAssertTrue(panel.collectionBehavior.contains(.canJoinAllSpaces))
        XCTAssertTrue(panel.collectionBehavior.contains(.fullScreenAuxiliary))
        XCTAssertGreaterThan(panel.level.rawValue, NSWindow.Level.popUpMenu.rawValue)
        XCTAssertTrue(panel.contentView is CandidateView)
        XCTAssertFalse(panel.isVisible)
    }
}

final class PanelPlacementTests: XCTestCase {
    private let screen = CGRect(x: 0, y: 0, width: 1440, height: 900)
    private let panel = CGSize(width: 200, height: 300)

    func testBelowTheCaret() {
        let caret = CGRect(x: 400, y: 600, width: 2, height: 18)
        let origin = PanelPlacement.origin(caret: caret, panel: panel, screen: screen)
        XCTAssertEqual(origin, CGPoint(x: 400, y: 600 - PanelPlacement.gap - 300))
    }

    func testFlipsAboveNearTheBottom() {
        let caret = CGRect(x: 400, y: 100, width: 2, height: 18)
        let origin = PanelPlacement.origin(caret: caret, panel: panel, screen: screen)
        XCTAssertEqual(origin, CGPoint(x: 400, y: 118 + PanelPlacement.gap))
    }

    func testMovesLeftNearTheRightEdge() {
        let caret = CGRect(x: 1400, y: 600, width: 2, height: 18)
        let origin = PanelPlacement.origin(caret: caret, panel: panel, screen: screen)
        XCTAssertEqual(origin.x, 1440 - 200)
    }

    func testStaysOnScreenAtTheLeft() {
        let caret = CGRect(x: -50, y: 600, width: 2, height: 18)
        XCTAssertEqual(PanelPlacement.origin(caret: caret, panel: panel, screen: screen).x, 0)
    }

    func testScreenTooShortKeepsThePanelVisible() {
        let small = CGRect(x: 0, y: 0, width: 1440, height: 320)
        let caret = CGRect(x: 400, y: 150, width: 2, height: 18)
        let origin = PanelPlacement.origin(caret: caret, panel: panel, screen: small)
        XCTAssertGreaterThanOrEqual(origin.y, small.minY)
        XCTAssertLessThanOrEqual(origin.y + panel.height, small.maxY)
    }

    func testSecondScreenWithOffsetOrigin() {
        let second = CGRect(x: 1440, y: -200, width: 1920, height: 1080)
        let caret = CGRect(x: 3300, y: -150, width: 2, height: 18)
        let origin = PanelPlacement.origin(caret: caret, panel: panel, screen: second)
        XCTAssertEqual(origin.x, 1440 + 1920 - 200)
        XCTAssertEqual(origin.y, -150 + 18 + PanelPlacement.gap)
    }

    func testPicksTheScreenTheCaretIsOn() {
        let frames = [screen, CGRect(x: 1440, y: 0, width: 1920, height: 1080)]
        XCTAssertEqual(
            PanelPlacement.screenIndex(for: CGRect(x: 2000, y: 500, width: 2, height: 18), frames: frames), 1)
        XCTAssertEqual(
            PanelPlacement.screenIndex(for: CGRect(x: 10, y: 10, width: 2, height: 18), frames: frames), 0)
        // Off every screen: the nearest.
        XCTAssertEqual(
            PanelPlacement.screenIndex(for: CGRect(x: 5000, y: 500, width: 2, height: 18), frames: frames), 1)
        XCTAssertNil(PanelPlacement.screenIndex(for: .zero, frames: []))
    }
}
