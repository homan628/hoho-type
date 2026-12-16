import AppKit
import XCTest

@testable import HohoTypeKit

/// What the app receives around Return and a change of focus, with the
/// stand-in engine: a key the shell uses must not reach the app as well, and
/// text being typed stays in the field it was typed in.
final class InputRegressionTests: XCTestCase {
    private var engine: Engine!
    private var client: FakeTextClient!
    private var display: FakeDisplay!
    private var scheduler: ManualScheduler!
    private var now: UInt64 = 1_700_000_000_000
    private var session: ClientSession!

    override func setUpWithError() throws {
        engine = try makeStubEngine()
        client = FakeTextClient()
        display = FakeDisplay()
        scheduler = ManualScheduler()
        session = makeSession()
    }

    private func makeSession() -> ClientSession {
        ClientSession(
            engine: engine, systemModeIdentifier: InputModes.mixed, display: display,
            keyPoster: FakeKeyPoster(), clock: { [unowned self] in self.now },
            schedule: { [unowned self] in self.scheduler.schedule($0, $1) })
    }

    private func type(_ letters: String, in session: ClientSession? = nil, on client: FakeTextClient? = nil) {
        for letter in letters {
            now += 100
            _ = (session ?? self.session).handle(Keys.character(String(letter)), client: client ?? self.client)
        }
    }

    private func inserts(_ client: FakeTextClient) -> Int {
        client.calls.filter { $0 == "insert" }.count
    }

    /// The left Shift key going down or up. Modifier keys always reach the app.
    private func leftShift(_ pressed: Bool) {
        now += 50
        let flags = pressed ? Keys.shiftFlag | Keys.leftShiftBit : 0
        XCTAssertFalse(session.handle(Keys.flagsChanged(Keys.leftShift, flags: flags), client: client))
    }

    // MARK: Return

    /// One Return, however the app names the key: the letters are inserted
    /// once and the app does not get the key; the next Return is the app's.
    private func checkReturn(_ returnKey: RawKeyEvent, file: StaticString = #filePath, line: UInt = #line) {
        type("lol")
        XCTAssertEqual(client.markedString, "lol", file: file, line: line)
        XCTAssertEqual(inserts(client), 0, file: file, line: line)

        XCTAssertTrue(session.handle(returnKey, client: client), "the app got Return as well", file: file, line: line)
        XCTAssertEqual(client.string, "lol", file: file, line: line)
        XCTAssertNil(client.marked, file: file, line: line)
        XCTAssertNil(display.list, file: file, line: line)
        XCTAssertEqual(inserts(client), 1, file: file, line: line)

        let calls = client.calls
        XCTAssertFalse(session.handle(returnKey, client: client), "Return was swallowed", file: file, line: line)
        XCTAssertEqual(client.calls, calls, "nothing is written for a key left to the app", file: file, line: line)
        XCTAssertEqual(client.string, "lol", file: file, line: line)
    }

    func testReturnWithTextBeingTypedIsUsedOnce() {
        checkReturn(Keys.special(Keys.return))
    }

    func testEnterOnTheNumberPadWithTextBeingTypedIsUsedOnce() {
        checkReturn(Keys.special(76))
    }

    func testReturnWithoutAKeyCodeWithTextBeingTypedIsUsedOnce() {
        checkReturn(Keys.character("\r"))
    }

    func testReturnWithNothingBeingTypedIsLeftToTheApp() {
        XCTAssertFalse(session.handle(Keys.special(Keys.return), client: client))
        XCTAssertFalse(session.handle(Keys.special(76), client: client))
        XCTAssertFalse(session.handle(Keys.character("\r"), client: client))
        XCTAssertEqual(client.calls, [])
        XCTAssertEqual(client.string, "")
    }

    func testShiftReturnWithTextBeingTypedIsUsedOnceAndIsNotALoneShift() {
        type("lol")
        leftShift(true)
        let shifted = Keys.special(Keys.return, flags: Keys.shiftFlag | Keys.leftShiftBit)
        XCTAssertTrue(session.handle(shifted, client: client))
        leftShift(false)
        scheduler.runAll()
        XCTAssertEqual(client.string, "lol")
        XCTAssertNil(client.marked)
        XCTAssertEqual(inserts(client), 1)
        XCTAssertEqual(client.selectedModes, [], "Shift held for Return switched the way of typing")

        // Still Chinese: the next letters are typed text again.
        type("ne")
        XCTAssertEqual(client.markedString, "ne")
    }

    func testReturnAfterEscapeIsLeftToTheApp() {
        type("ne")
        XCTAssertTrue(session.handle(Keys.special(Keys.escape), client: client))
        let calls = client.calls
        XCTAssertFalse(session.handle(Keys.special(Keys.return), client: client))
        XCTAssertEqual(client.calls, calls)
        XCTAssertEqual(client.string, "")
    }

    // MARK: Focus

    func testTextBeingTypedStaysInTheFieldThatLosesFocusInTheSameApp() {
        let first = client!
        let second = FakeTextClient("乙")
        type("ne")
        XCTAssertEqual(first.markedString, "ne")

        // The system finishes the field that loses focus, then activates the next.
        session.finish(client: first)
        session.activate(client: second, systemModeIdentifier: InputModes.mixed)
        XCTAssertEqual(first.string, "ne")
        XCTAssertNil(first.marked)
        XCTAssertNil(display.list)
        XCTAssertEqual(second.string, "乙", "the next field got text it did not type")
        XCTAssertEqual(inserts(second), 0)
        XCTAssertNil(second.marked)

        type("a", on: second)
        XCTAssertEqual(second.markedString, "a", "letters of the other field came along")
        XCTAssertTrue(session.handle(Keys.special(Keys.space), client: second))
        XCTAssertEqual(second.string, "乙測試")
        XCTAssertEqual(first.string, "ne")

        // Back in the first field nothing of either is left over.
        session.finish(client: second)
        session.activate(client: first, systemModeIdentifier: InputModes.mixed)
        let calls = first.calls
        XCTAssertFalse(session.handle(Keys.special(Keys.return), client: first))
        XCTAssertEqual(first.calls, calls)
        XCTAssertEqual(first.string, "ne")
    }

    func testTextBeingTypedStaysInTheFieldThatLosesFocusToAnotherApp() {
        let first = client!
        let second = FakeTextClient()
        let other = makeSession()
        type("ne")

        session.finish(client: first)
        other.activate(client: second, systemModeIdentifier: InputModes.mixed)
        XCTAssertEqual(first.string, "ne")
        XCTAssertNil(first.marked)
        XCTAssertEqual(second.calls.filter { $0 == "insert" || $0 == "mark" }, [])

        type("a", in: other, on: second)
        XCTAssertEqual(second.markedString, "a")
        XCTAssertEqual(first.string, "ne")

        // The first app comes back while the other is still typing.
        other.finish(client: second)
        session.activate(client: first, systemModeIdentifier: InputModes.mixed)
        XCTAssertEqual(second.string, "a")
        XCTAssertNil(second.marked)
        XCTAssertEqual(first.string, "ne")
        type("a")
        XCTAssertEqual(first.string, "nea")
        XCTAssertEqual(first.markedString, "a")
    }

    func testEnglishChosenInOneAppIsEnglishInTheNextAndChineseAgainInBoth() {
        let first = client!
        let second = FakeTextClient()
        let other = makeSession()
        type("ne")
        leftShift(true)
        leftShift(false)
        scheduler.runAll()
        XCTAssertEqual(first.string, "ne", "the letters are committed when the way of typing changes")
        XCTAssertNil(first.marked)

        session.finish(client: first)
        other.activate(client: second, systemModeIdentifier: InputModes.mixed)
        now += 100
        XCTAssertFalse(other.handle(Keys.character("a"), client: second), "English: the app types the letter")
        XCTAssertEqual(second.calls.filter { $0 == "insert" || $0 == "mark" }, [])

        // Back to Chinese in the second app, and the first one follows.
        now += 100
        XCTAssertFalse(other.handle(
            Keys.flagsChanged(Keys.leftShift, flags: Keys.shiftFlag | Keys.leftShiftBit), client: second))
        now += 50
        XCTAssertFalse(other.handle(Keys.flagsChanged(Keys.leftShift, flags: 0), client: second))
        scheduler.runAll()
        other.finish(client: second)
        session.activate(client: first, systemModeIdentifier: InputModes.mixed)
        type("a")
        XCTAssertEqual(first.markedString, "a")
        XCTAssertEqual(first.string, "nea")
    }
}
