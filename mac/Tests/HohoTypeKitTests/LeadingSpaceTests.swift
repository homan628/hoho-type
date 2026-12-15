import AppKit
import XCTest

@testable import HohoTypeKit

/// After an English word the engine answers a preedit of one space, then
/// " hel" as letters follow; Return or an arrow then comes back unhandled with
/// the preedit gone. The stand-in does not do this, so the replies are made up.
final class LeadingSpaceTests: XCTestCase {
    private var client: FakeTextClient!
    private var display: FakeDisplay!
    private var status: FakeStatus!
    private var session: ClientSession!
    private var replies: [EngineReply] = []

    override func setUpWithError() throws {
        client = FakeTextClient("hello")
        display = FakeDisplay()
        status = FakeStatus()
        session = ClientSession(
            engine: try makeStubEngine(), systemModeIdentifier: InputModes.mixed, display: display,
            status: status, keyPoster: FakeKeyPoster(), clock: { 1_700_000_000_000 },
            schedule: { _, _ in {} })
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        session.replyForTesting = { [unowned self] _ in self.replies.removeFirst() }
    }

    private func reply(
        handled: Bool = true, commit: String? = nil, preedit: String?, candidates: [String] = [],
        punctuation: EngineReply.Punctuation = .half
    ) -> EngineReply {
        var reply = EngineReply()
        reply.handled = handled
        reply.commit = commit
        reply.preedit = preedit.map { .init(text: $0, caret: $0.unicodeScalars.count) }
        reply.candidates = candidates.enumerated().map { .init(label: "\($0.offset + 1)", text: $0.element) }
        reply.highlighted = candidates.isEmpty ? nil : 0
        reply.pageCount = candidates.isEmpty ? 0 : 1
        reply.mode = .mixed
        reply.punctuation = punctuation
        return reply
    }

    @discardableResult
    private func send(_ key: RawKeyEvent, _ answer: EngineReply) -> Bool {
        replies = [answer]
        return session.handle(key, client: client)
    }

    func testASpaceAloneIsShownUnderlinedWithNoMenu() {
        XCTAssertTrue(send(Keys.special(Keys.space), reply(commit: "", preedit: " ")))
        XCTAssertEqual(client.string, "hello ")
        XCTAssertEqual(client.markedString, " ")
        XCTAssertEqual(
            client.lastMarkedAttributes?.attribute(.underlineStyle, at: 0, effectiveRange: nil) as? Int,
            NSUnderlineStyle.single.rawValue)
        XCTAssertNil(display.list)
    }

    func testLettersAfterTheSpaceLineUpWithTheFirstLetter() {
        send(Keys.special(Keys.space), reply(preedit: " "))
        client.caretIndexes = []
        XCTAssertTrue(send(Keys.character("h"), reply(preedit: " h", candidates: ["hello", "係"])))
        XCTAssertEqual(client.markedString, " h")
        XCTAssertNotNil(display.list)
        XCTAssertEqual(client.caretIndexes, [1], "the candidate window goes by h, not the space")

        // The badge too.
        client.caretIndexes = []
        send(Keys.character(".", flags: Keys.controlFlag),
             reply(preedit: " h", candidates: ["hello"], punctuation: .full))
        XCTAssertEqual(status.labels, ["中 全"])
        XCTAssertEqual(client.caretIndexes, [1, 1])
    }

    func testReturnGoesToTheAppAfterTheSpaceIsCleared() {
        send(Keys.special(Keys.space), reply(preedit: " "))
        XCTAssertFalse(send(Keys.special(Keys.return), reply(handled: false, preedit: nil)))
        XCTAssertNil(client.marked, "the marked space is gone before the app gets Return")
        XCTAssertEqual(client.string, "hello")
        XCTAssertEqual(client.calls.last, "mark")
        XCTAssertNil(display.list)
    }

    func testAnArrowWithLettersBeingTyped() {
        send(Keys.character("h"), reply(preedit: " he", candidates: ["he"]))
        XCTAssertFalse(send(Keys.special(Keys.down), reply(handled: false, preedit: nil)))
        XCTAssertNil(client.marked)
        XCTAssertNil(display.list)
    }

    func testAnchorIndexes() {
        XCTAssertEqual(PreeditText.anchorIndex(for: .init(text: " ", caret: 1)), 1)
        XCTAssertEqual(PreeditText.anchorIndex(for: .init(text: " hel", caret: 4)), 1)
        XCTAssertEqual(PreeditText.anchorIndex(for: .init(text: "hel", caret: 3)), 0)
        XCTAssertEqual(
            PreeditText.anchorIndex(for: .init(
                text: " 😀ab", caret: 4,
                segments: [.init(start: 0, length: 2, focused: false), .init(start: 2, length: 2, focused: true)])),
            3, "a focused segment counts in UTF-16")
    }
}
