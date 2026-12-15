import AppKit
import XCTest

@testable import HohoTypeKit

/// The shell end to end, without the system: key events go in, the stand-in
/// engine answers, and the text field, candidate window and mode requests are
/// checked.
final class ClientSessionTests: XCTestCase {
    private var engine: Engine!
    private var client: FakeTextClient!
    private var display: FakeDisplay!
    private var poster: FakeKeyPoster!
    private var scheduler: ManualScheduler!
    private var now: UInt64 = 1_700_000_000_000
    private var session: ClientSession!

    override func setUpWithError() throws {
        engine = try makeStubEngine()
        client = FakeTextClient()
        display = FakeDisplay()
        poster = FakeKeyPoster()
        scheduler = ManualScheduler()
        session = makeSession(mode: InputModes.mixed)
    }

    private func makeSession(mode: String, engine: Engine?? = nil) -> ClientSession {
        ClientSession(
            engine: engine ?? self.engine, systemModeIdentifier: mode, display: display,
            keyPoster: poster, clock: { [unowned self] in self.now },
            schedule: { [unowned self] in self.scheduler.schedule($0, $1) })
    }

    @discardableResult
    private func type(_ letters: String) -> [Bool] {
        letters.map { session.handle(Keys.character(String($0)), client: client) }
    }

    @discardableResult
    private func press(_ keyCode: UInt16, flags: UInt = 0) -> Bool {
        return session.handle(Keys.special(keyCode, flags: flags), client: client)
    }

    private func tapShift(_ keyCode: UInt16) {
        let bit = keyCode == Keys.leftShift ? Keys.leftShiftBit : Keys.rightShiftBit
        XCTAssertFalse(session.handle(
            Keys.flagsChanged(keyCode, flags: Keys.shiftFlag | bit), client: client))
        now += 80
        XCTAssertFalse(session.handle(Keys.flagsChanged(keyCode, flags: 0), client: client))
    }

    private func leftShift(_ pressed: Bool, timestamp: TimeInterval) throws {
        let flags = pressed ? Keys.shiftFlag | Keys.leftShiftBit : 0
        let event = try XCTUnwrap(NSEvent.keyEvent(
            with: .flagsChanged, location: .zero, modifierFlags: .init(rawValue: flags),
            timestamp: timestamp, windowNumber: 0, context: nil, characters: "",
            charactersIgnoringModifiers: "", isARepeat: false, keyCode: Keys.leftShift))
        XCTAssertFalse(session.handle(try XCTUnwrap(RawKeyEvent(event)), client: client))
    }

    func testControlClickDoesNotInvalidateUnchangedCandidateMenuWhenControlIsReleased() throws {
        type("hi")
        let before = try XCTUnwrap(display.list)
        let code = KeyTranslator.KeyCode.leftControl
        XCTAssertFalse(session.handle(Keys.flagsChanged(code, flags: Keys.controlFlag), client: client))
        let shows = display.showCount
        XCTAssertFalse(session.handle(Keys.flagsChanged(code, flags: 0), client: client))
        XCTAssertEqual(display.list, before)
        XCTAssertEqual(display.showCount, shows)
        XCTAssertTrue(session.setPreference(index: 1, action: .always, client: client))
        XCTAssertEqual(display.list?.items.first?.text, before.items[1].text)
        XCTAssertEqual(client.markedString, "hi")
    }

    func testShiftTapSurvivesLateDeliveryOfTheRelease() throws {
        let start = ProcessInfo.processInfo.systemUptime - 1
        try leftShift(true, timestamp: start)
        now += 500
        try leftShift(false, timestamp: start + 0.08)
        XCTAssertEqual(session.reportedMode, .english)
    }

    func testLongShiftIsNotATapWhenBothEventsWereQueued() throws {
        let start = ProcessInfo.processInfo.systemUptime - 1
        try leftShift(true, timestamp: start)
        try leftShift(false, timestamp: start + 0.6)
        XCTAssertEqual(session.reportedMode, .mixed)
    }

    func testShiftWithSideBitsButNoKeyCode() {
        for (bit, mode) in [(Keys.leftShiftBit, EngineReply.Mode.english), (Keys.rightShiftBit, .mixed)] {
            XCTAssertFalse(session.handle(Keys.flagsChanged(0, flags: Keys.shiftFlag | bit), client: client))
            now += 80
            XCTAssertFalse(session.handle(Keys.flagsChanged(0, flags: 0), client: client))
            XCTAssertEqual(session.reportedMode, mode)
        }
    }

    func testShiftWithNoKeyCodeNeverGuessesASideOrTogglesForACapital() {
        _ = session.handle(Keys.flagsChanged(0, flags: Keys.shiftFlag), client: client)
        _ = session.handle(Keys.flagsChanged(0, flags: 0), client: client)
        XCTAssertEqual(session.reportedMode, .mixed)
        let flags = Keys.shiftFlag | Keys.leftShiftBit
        _ = session.handle(Keys.flagsChanged(0, flags: flags), client: client)
        _ = session.handle(Keys.character("A", flags: flags), client: client)
        _ = session.handle(Keys.flagsChanged(0, flags: 0), client: client)
        XCTAssertEqual(session.reportedMode, .mixed)
    }

    func testMissingShiftReleaseWhileAwayDoesNotSwallowTheNextTap() {
        _ = session.handle(Keys.flagsChanged(Keys.leftShift, flags: Keys.shiftFlag), client: client)
        session.finish(client: client)
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        _ = session.handle(Keys.flagsChanged(Keys.leftShift, flags: Keys.shiftFlag), client: client)
        _ = session.handle(Keys.flagsChanged(Keys.leftShift, flags: 0), client: client)
        XCTAssertEqual(session.reportedMode, .english)
    }

    func testShiftWithNoKeyCodeAndAnotherModifierIsNotATap() {
        let left = Keys.shiftFlag | Keys.leftShiftBit
        let control = NSEvent.ModifierFlags.control.rawValue
        for chord in [[left, left | control, left, 0], [control, left | control, left, 0]] {
            for flags in chord {
                _ = session.handle(Keys.flagsChanged(0, flags: flags), client: client)
            }
            XCTAssertEqual(session.reportedMode, .mixed)
        }
    }

    func testUnnamedCommandReleaseDoesNotBlockLaterShiftTaps() {
        let command = NSEvent.ModifierFlags.command.rawValue | 0x0008
        _ = session.handle(Keys.flagsChanged(55, flags: command), client: client)
        _ = session.handle(Keys.flagsChanged(0, flags: 0), client: client)
        for mode in [EngineReply.Mode.english, .mixed] {
            _ = session.handle(Keys.flagsChanged(0, flags: Keys.shiftFlag | Keys.leftShiftBit), client: client)
            now += 80
            _ = session.handle(Keys.flagsChanged(0, flags: 0), client: client)
            XCTAssertEqual(session.reportedMode, mode)
        }
    }

    func testUnnamedShiftReleaseWithCommandStillDownCancelsOnlyThatTap() {
        let left = Keys.shiftFlag | Keys.leftShiftBit
        let command = NSEvent.ModifierFlags.command.rawValue | 0x0008
        for flags in [left, command, 0] {
            _ = session.handle(Keys.flagsChanged(0, flags: flags), client: client)
        }
        XCTAssertEqual(session.reportedMode, .mixed)
        _ = session.handle(Keys.flagsChanged(0, flags: left), client: client)
        _ = session.handle(Keys.flagsChanged(0, flags: 0), client: client)
        XCTAssertEqual(session.reportedMode, .english)
    }

    // MARK: Typing

    func testLettersBecomeUnderlinedTextWithAMenu() {
        XCTAssertEqual(type("nei"), [true, true, true])
        XCTAssertEqual(client.string, "nei")
        XCTAssertEqual(client.markedString, "nei")
        XCTAssertEqual(client.selection, NSRange(location: 3, length: 0))
        XCTAssertEqual(display.list?.items.count, 9)
        XCTAssertEqual(display.list?.items.first, .init(label: "1", text: "測試", note: "速", canCustomize: true))
        XCTAssertEqual(display.list?.highlighted, 0)
        XCTAssertEqual(display.list?.pageCount, 2)
        XCTAssertEqual(display.caret, client.caret)
    }

    func testSpaceCommitsAndHidesTheMenu() {
        type("nei")
        XCTAssertTrue(press(Keys.space))
        XCTAssertEqual(client.string, "測試")
        XCTAssertNil(client.marked)
        XCTAssertNil(display.list)
    }

    func testKeysTheEngineDoesNotUseGoToTheApp() {
        XCTAssertFalse(press(Keys.space))
        XCTAssertFalse(press(Keys.backspace))
        XCTAssertFalse(session.handle(Keys.character("1"), client: client))
        XCTAssertEqual(client.calls, [])
    }

    func testReturnCommitsTheLetters() {
        type("lol")
        XCTAssertTrue(press(Keys.return))
        XCTAssertEqual(client.string, "lol")
        XCTAssertNil(client.marked)
    }

    func testEscapeClearsTheTextBeingTyped() {
        type("ne")
        XCTAssertTrue(press(Keys.escape))
        XCTAssertEqual(client.string, "")
        XCTAssertNil(client.marked)
        XCTAssertNil(display.list)
    }

    func testBackspaceRemovesALetter() {
        type("ne")
        XCTAssertTrue(press(Keys.backspace))
        XCTAssertEqual(client.markedString, "n")
        XCTAssertTrue(press(Keys.backspace))
        XCTAssertNil(client.marked)
        XCTAssertEqual(client.string, "")
        XCTAssertNil(display.list)
    }

    func testDigitsChooseAndPunctuationFollows() {
        type("a")
        XCTAssertTrue(session.handle(Keys.character("3"), client: client))
        XCTAssertEqual(client.string, "輸入")
        type("a")
        XCTAssertTrue(session.handle(Keys.character(","), client: client))
        XCTAssertEqual(client.string, "輸入測試,")
    }

    func testMovingInTheMenuDoesNotRewriteTheText() {
        type("a")
        let marks = client.calls.filter { $0 == "mark" }.count
        XCTAssertTrue(press(Keys.down))
        XCTAssertEqual(display.list?.highlighted, 1)
        XCTAssertEqual(client.calls.filter { $0 == "mark" }.count, marks)

        XCTAssertTrue(session.handle(Keys.character("="), client: client))
        XCTAssertEqual(display.list?.page, 1)
        XCTAssertEqual(display.list?.items.count, 3)
        XCTAssertEqual(display.list?.items.first?.label, "1")
    }

    func testClickChoosesACandidate() {
        type("a")
        session.choose(index: 4, client: client)
        XCTAssertEqual(client.string, "日本語")
        XCTAssertNil(display.list)
    }

    func testFinishCommitsWhatIsBeingTyped() {
        type("ne")
        session.finish(client: client)
        XCTAssertEqual(client.string, "ne")
        XCTAssertNil(client.marked)
        XCTAssertNil(display.list)
    }

    func testTextGoesInAtTheCaret() {
        client = FakeTextClient("我話。")
        client.selection = NSRange(location: 2, length: 0)
        type("a")
        XCTAssertEqual(client.string, "我話a。")
        press(Keys.space)
        XCTAssertEqual(client.string, "我話測試。")
        XCTAssertEqual(client.selection, NSRange(location: 4, length: 0))
    }

    // MARK: Command and modifier keys

    func testCommandShortcutsAlwaysReachTheApp() {
        type("ne")
        XCTAssertFalse(session.handle(Keys.character("a", flags: Keys.commandFlag), client: client))
        XCTAssertEqual(client.markedString, "ne")
        XCTAssertFalse(session.handle(Keys.character("v", flags: Keys.commandFlag), client: client))
    }

    private func f5(flags: UInt = 0) -> RawKeyEvent {
        RawKeyEvent(kind: .keyDown, keyCode: 96, characters: "\u{F708}",
                    charactersIgnoringModifiers: "\u{F708}", modifierFlags: flags)
    }

    func testFunctionKeysReachTheApp() {
        XCTAssertFalse(session.handle(f5(), client: client))
        XCTAssertEqual(client.calls, [])
        type("ne")
        XCTAssertFalse(session.handle(f5(), client: client))
        XCTAssertEqual(client.markedString, "ne")
    }

    func testFunctionKeyWhileShiftIsHeldCancelsTheLoneTap() {
        _ = session.handle(Keys.flagsChanged(Keys.leftShift, flags: Keys.shiftFlag | Keys.leftShiftBit), client: client)
        XCTAssertFalse(session.handle(f5(flags: Keys.shiftFlag | Keys.leftShiftBit), client: client))
        _ = session.handle(Keys.flagsChanged(Keys.leftShift, flags: 0), client: client)
        XCTAssertEqual(session.reportedMode, .mixed)
        XCTAssertEqual(client.selectedModes, [])
    }

    func testCommitThatComesWithAKeyLeftToTheApp() {
        // Caps Lock found on while letters are being typed: the letters are
        // committed and the key itself goes to the app.
        type("ne")
        XCTAssertFalse(session.handle(Keys.character("A", flags: Keys.capsFlag), client: client))
        XCTAssertEqual(client.string, "ne")
        XCTAssertNil(client.marked)
        XCTAssertNil(display.list)
    }

    // MARK: Taking back a commit

    func testBackspaceAfterCommitTakesItBack() {
        client = FakeTextClient("前文")
        type("nei")
        press(Keys.space)
        XCTAssertEqual(client.string, "前文測試")

        XCTAssertTrue(press(Keys.backspace))
        XCTAssertEqual(client.string, "前文nei")
        XCTAssertEqual(client.markedString, "nei")
        XCTAssertEqual(display.list?.items.count, 9)
        XCTAssertEqual(poster.posted, 0)
    }

    func testTakingBackACharacterOutsideTheBMP() {
        client = FakeTextClient("x")
        type("a")
        _ = session.handle(Keys.character("8"), client: client)
        XCTAssertEqual(client.string, "x😀")
        XCTAssertTrue(press(Keys.backspace))
        XCTAssertEqual(client.string, "xa")
        XCTAssertEqual(client.markedString, "a")
    }

    func testAppWithoutCaretKeepsBackspaceForItself() {
        // The engine never asks to take text back from an app that does not
        // tell what is before the caret; Backspace is the app's.
        client.reportsCaret = false
        type("nei")
        press(Keys.space)
        XCTAssertEqual(client.string, "測試")
        let calls = client.calls
        XCTAssertFalse(press(Keys.backspace))
        XCTAssertEqual(poster.posted, 0)
        XCTAssertEqual(client.calls, calls)
    }

    /// 重要 is in the field, 測試 has just been committed, and the app still
    /// says the caret is after 重要.
    private func commitWithALateCaret() {
        client = FakeTextClient("重要")
        type("nei")
        press(Keys.space)
        XCTAssertEqual(client.string, "重要測試")
        client.staleSelection = NSRange(location: 2, length: 0)
    }

    func testLateCaretGetsBackspaceKeys() {
        commitWithALateCaret()
        XCTAssertTrue(press(Keys.backspace))
        XCTAssertEqual(poster.posted, 2)
        // Nothing else happens until the app has had the keys.
        XCTAssertNil(client.marked)
        XCTAssertNil(display.list)

        client.staleSelection = nil
        for _ in 0..<2 {
            XCTAssertFalse(press(Keys.backspace), "the sent keys go to the app")
            client.deleteBackward()
        }
        scheduler.runAll()
        XCTAssertEqual(client.string, "重要nei")
        XCTAssertEqual(client.markedString, "nei")
        XCTAssertEqual(display.list?.items.count, 9)
        XCTAssertEqual(scheduler.pendingCount, 0)
    }

    func testSentKeysThatNeverArriveDoNotBlockTyping() {
        commitWithALateCaret()
        press(Keys.backspace)
        XCTAssertEqual(poster.posted, 2)
        client.staleSelection = nil
        scheduler.runAll() // the timeout
        XCTAssertEqual(client.markedString, "nei")
        // Typing goes on as usual.
        XCTAssertEqual(type("h"), [true])
        XCTAssertEqual(client.markedString, "neih")
    }

    func testAnotherKeyWhileWaitingCarriesOnFirst() {
        commitWithALateCaret()
        press(Keys.backspace)
        client.staleSelection = nil
        XCTAssertEqual(type("h"), [true])
        XCTAssertEqual(client.markedString, "neih")
    }

    func testLateCaretWithoutKeysLeavesTheCommit() {
        poster.canPost = false
        commitWithALateCaret()
        XCTAssertTrue(press(Keys.backspace))
        XCTAssertEqual(poster.posted, 0)
        XCTAssertEqual(client.string, "重要測試nei")
        XCTAssertEqual(client.markedString, "nei")
    }

    func testLateCaretIsNotUsedForDeleting() {
        commitWithALateCaret()
        XCTAssertTrue(press(Keys.backspace))
        XCTAssertEqual(client.string, "重要測試", "nothing was removed through a range")
        XCTAssertEqual(poster.posted, 2)
    }

    func testAppAnsweringAFixedCaretIsNotBelievedAgain() {
        // An app that always says the caret is at 0.
        client.staleSelection = NSRange(location: 0, length: 0)
        type("nei")
        press(Keys.space)
        XCTAssertEqual(client.string, "測試")
        // Found out on the next key: the engine is told nothing about the
        // text before the caret, so it leaves Backspace to the app.
        let calls = client.calls
        XCTAssertFalse(press(Keys.backspace))
        XCTAssertEqual(poster.posted, 0)
        XCTAssertEqual(client.calls, calls)
        XCTAssertEqual(client.string, "測試")
    }

    // MARK: As shipped

    func testAsShippedShiftAloneDoesNothingAndBackspaceIsTheApps() throws {
        session = makeSession(mode: InputModes.mixed, engine: .some(try makeStubEngine(asShipped: true)))
        type("nei")
        tapShift(Keys.leftShift)
        tapShift(Keys.rightShift)
        XCTAssertEqual(session.reportedMode, .mixed)
        XCTAssertEqual(client.selectedModes, [])
        XCTAssertEqual(client.markedString, "nei")
        press(Keys.space)
        XCTAssertEqual(client.string, "測試")
        XCTAssertFalse(press(Keys.backspace), "Backspace goes to the app")
        XCTAssertEqual(poster.posted, 0)
        XCTAssertNil(client.marked)
    }

    // MARK: Waking the engine

    /// What the engine answers to a Shift key let go alone when a setting
    /// makes it switch: nothing yet, and a wake after a moment.
    private var askForAWake: EngineReply {
        var reply = EngineReply()
        reply.wakeMs = 150
        reply.mode = .mixed
        return reply
    }

    func testTheWakeTheEngineAsksForIsScheduled() {
        let wake = askForAWake
        session.replyForTesting = { $0.isModifier ? wake : nil }
        tapShift(Keys.rightShift)
        XCTAssertEqual(scheduler.pendingCount, 1)
        scheduler.runAll()
        XCTAssertEqual(scheduler.pendingCount, 0)
        XCTAssertEqual(session.reportedMode, .mixed)
        XCTAssertEqual(client.calls, [])
    }

    func testAnyOtherCallCancelsTheWake() {
        let wake = askForAWake
        session.replyForTesting = { $0.isModifier ? wake : nil }
        tapShift(Keys.leftShift)
        XCTAssertEqual(type("a"), [true])
        XCTAssertEqual(scheduler.pendingCount, 0, "a key")
        tapShift(Keys.leftShift)
        session.choose(index: 0, client: client)
        XCTAssertEqual(scheduler.pendingCount, 0, "a click")
        tapShift(Keys.leftShift)
        session.finish(client: client)
        XCTAssertEqual(scheduler.pendingCount, 0, "losing focus")
        tapShift(Keys.leftShift)
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        XCTAssertEqual(scheduler.pendingCount, 0, "getting focus")
    }

    private func convertKey(_ letter: String = "F", repeatKey: Bool = false) -> RawKeyEvent {
        var event = Keys.character(letter, flags: NSEvent.ModifierFlags([.control, .shift]).rawValue)
        event.isRepeat = repeatKey
        return event
    }

    func testScriptShortcutIsLimitedToTheSelectionOrCurrentLine() {
        client = FakeTextClient("第一行🙂\r\n頭髮，其他字")
        client.selection = NSRange(location: ("第一行🙂\r\n頭髮" as NSString).length, length: 0)
        XCTAssertTrue(session.handle(convertKey("f"), client: client))
        XCTAssertEqual(client.string, "第一行🙂\r\n头发，其他字")
        XCTAssertTrue(session.handle(convertKey(repeatKey: true), client: client))
        XCTAssertEqual(client.string, "第一行🙂\r\n头发，其他字")
        XCTAssertTrue(session.handle(convertKey(), client: client))
        XCTAssertEqual(client.string, "第一行🙂\r\n頭髮，其他字")
        XCTAssertEqual(poster.posted, 0)
        XCTAssertTrue(display.list == nil)
        session.finish(client: client)
        XCTAssertEqual(scheduler.pendingCount, 0)
    }

    func testScriptShortcutCanUseControlFWhenTheUnmodifiedKeyIsAbsent() {
        client = FakeTextClient("頭髮")
        let flags = NSEvent.ModifierFlags([.control, .shift]).rawValue
        let event = RawKeyEvent(kind: .keyDown, keyCode: 3, characters: "\u{6}", modifierFlags: flags)
        XCTAssertTrue(session.handle(event, client: client))
        XCTAssertEqual(client.string, "头发")
        let unrelated = RawKeyEvent(kind: .keyDown, keyCode: 3, characters: nil, modifierFlags: flags)
        XCTAssertFalse(session.handle(unrelated, client: client))
        XCTAssertEqual(client.string, "头发")
    }

    func testConversionRestoresTheExactSelectionAndForgetsItOnFocusLossOrTimeout() {
        client = FakeTextClient("資料🙂發文字")
        client.selection = (client.string as NSString).range(of: "發")
        XCTAssertTrue(session.handle(convertKey(), client: client))
        XCTAssertEqual(client.string, "資料🙂发文字")
        XCTAssertTrue(session.handle(convertKey(), client: client))
        XCTAssertEqual(client.string, "資料🙂發文字")
        XCTAssertTrue(session.handle(convertKey(), client: client))
        scheduler.runAll()
        XCTAssertFalse(session.handle(convertKey(), client: client))
        XCTAssertEqual(client.string, "資料🙂发文字")
        client = FakeTextClient("發")
        XCTAssertTrue(session.handle(convertKey(), client: client))
        session.finish(client: client)
        client = FakeTextClient("发")
        XCTAssertFalse(session.handle(convertKey(), client: client))
        XCTAssertEqual(client.string, "发")
    }

    func testScriptConversionNeedsTheExactChordAndVerifiableCommittedText() {
        client = FakeTextClient("頭髮")
        for flags: NSEvent.ModifierFlags in [.control, [.control, .option, .shift], [.control, .command, .shift]] {
            XCTAssertFalse(session.handle(Keys.character("f", flags: flags.rawValue), client: client))
        }
        client.reportsCaret = false
        XCTAssertFalse(session.handle(convertKey(), client: client))
        client.reportsCaret = true
        client.marked = NSRange(location: 0, length: 2)
        XCTAssertFalse(session.handle(convertKey(), client: client))
        client.marked = nil
        client.staleSelection = NSRange(location: 1, length: NSNotFound)
        XCTAssertFalse(session.handle(convertKey(), client: client))
        XCTAssertEqual(client.calls, [])
        XCTAssertEqual(client.string, "頭髮")
        XCTAssertEqual(poster.posted, 0)
    }

    private func offerPostalCode() {
        client = FakeTextClient("100000")
        var offer = EngineReply()
        offer.handled = true
        offer.commit = "5"
        offer.input = "1000005"
        offer.highlighted = 0
        offer.candidates = [.init(label: "␣", text: "東京都千代田区丸の内", note: "郵遞區號")]
        session.replyForTesting = { _ in offer }
        XCTAssertEqual(type("5"), [true])
        XCTAssertEqual(client.string, "1000005")
        var choose = EngineReply()
        choose.handled = true
        choose.deleteBefore = 7
        choose.commit = offer.candidates[0].text
        session.replyForTesting = { _ in choose }
    }

    func testPostalPickThroughIMKWithNoMarkedRange() {
        let host = MisbehavingIMKClient(.normal)
        let real = IMKTextClient(host)
        client = host.field
        host.field.text.setString("100000")
        host.field.selection = NSRange(location: 6, length: 0)
        var offer = EngineReply()
        offer.handled = true
        offer.input = "1000005"
        offer.commit = "5"
        offer.highlighted = 0
        offer.candidates = [.init(label: "␣", text: "東京都千代田区丸の内", note: "郵遞區號")]
        var pick = EngineReply()
        pick.handled = true
        pick.deleteBefore = 7
        pick.commit = offer.candidates[0].text
        var replies = [offer, pick]
        session.replyForTesting = { _ in replies.removeFirst() }
        XCTAssertTrue(session.handle(Keys.character("5"), client: real))
        XCTAssertEqual(real.markedRange().location, NSNotFound)
        XCTAssertTrue(session.handle(Keys.special(Keys.space), client: real))
        XCTAssertEqual(host.field.string, "東京都千代田区丸の内")
        XCTAssertEqual(poster.posted, 0)
    }

    func testPostalPickProtectsAnotherComposition() {
        offerPostalCode()
        client.marked = NSRange(location: 4, length: 3)
        XCTAssertTrue(press(Keys.space))
        XCTAssertEqual(client.string, "1000005")
        XCTAssertEqual(poster.posted, 0)
    }

    func testPostalPickReplacesOnlyVerifiedCode() {
        offerPostalCode()
        XCTAssertTrue(press(Keys.space))
        XCTAssertEqual(client.string, "東京都千代田区丸の内")
        XCTAssertEqual(poster.posted, 0)
    }

    func testPostalPickRejectsAnotherOccurrenceAndSelection() {
        for selection in [NSRange(location: 14, length: 0), NSRange(location: 7, length: 4)] {
            offerPostalCode()
            client.text.append("1000005")
            client.selection = selection
            XCTAssertTrue(press(Keys.space))
            XCTAssertEqual(client.string, "10000051000005")
            XCTAssertNil(display.list)
            XCTAssertEqual(poster.posted, 0)
        }
    }

    func testPostalPickNeverAppendsOnStaleText() {
        offerPostalCode()
        client.text.setString("1234567")
        XCTAssertTrue(press(Keys.space))
        XCTAssertEqual(client.string, "1234567")
        XCTAssertEqual(poster.posted, 0)
    }

    // MARK: Removing the space after an English word

    func testAKeyLeftToTheAppHasTheSpaceRemovedFirst() {
        client = FakeTextClient("我")
        var word = EngineReply()
        word.handled = true
        word.commit = "hello "
        var returnKey = EngineReply()
        returnKey.deleteBefore = 1
        var replies = [word, returnKey]
        session.replyForTesting = { _ in replies.removeFirst() }
        XCTAssertTrue(press(Keys.space))
        XCTAssertEqual(client.string, "我hello ")
        XCTAssertFalse(press(Keys.return), "Return goes on to the app")
        XCTAssertEqual(client.string, "我hello")
        XCTAssertEqual(poster.posted, 0)
    }

    func testAKeyLeftToTheAppNeverWaitsForSentBackspaceKeys() {
        // A late caret: only Backspace keys could remove the space, and the
        // app would get them after the key itself. The space stays.
        commitWithALateCaret()
        var returnKey = EngineReply()
        returnKey.deleteBefore = 1
        session.replyForTesting = { _ in returnKey }
        XCTAssertFalse(press(Keys.return))
        XCTAssertEqual(poster.posted, 0)
        XCTAssertEqual(client.string, "重要測試")
        XCTAssertEqual(scheduler.pendingCount, 0)
    }

    /// 我hello and the space after it have been committed by this session.
    private func commitWordAndSpace() -> EngineReply {
        client = FakeTextClient("我")
        var word = EngineReply()
        word.handled = true
        word.commit = "hello "
        session.replyForTesting = { _ in word }
        XCTAssertTrue(press(Keys.space))
        XCTAssertEqual(client.string, "我hello ")
        // The first letter after it: the space leaves the text for the start
        // of the text being typed, in one answer.
        var letter = EngineReply()
        letter.handled = true
        letter.deleteBefore = 1
        letter.preedit = .init(text: " t", caret: 2)
        letter.candidates = [.init(label: "1", text: "the")]
        letter.highlighted = 0
        letter.pageCount = 1
        return letter
    }

    func testTheSpaceAfterAWordBecomesTheStartOfTheTextBeingTyped() {
        let letter = commitWordAndSpace()
        session.replyForTesting = { _ in letter }
        client.calls = []
        XCTAssertEqual(type("t"), [true])
        XCTAssertEqual(client.string, "我hello t")
        XCTAssertEqual(client.markedString, " t")
        XCTAssertEqual(client.marked, NSRange(location: 6, length: 2))
        XCTAssertEqual(client.calls, ["mark"], "removed and shown in one step, with no marked text before")
        XCTAssertEqual(client.rangesWhileMarked, 0)
        XCTAssertEqual(poster.posted, 0)
        XCTAssertEqual(display.list?.items.first?.text, "the")
    }

    func testTheCaretForDeletingIsReadWhenTheAnswerIsCarriedOut() {
        // The app said where its caret is late when the key came, and has
        // caught up by the time the answer is carried out: the range is read
        // then, so no Backspace keys are needed.
        let letter = commitWordAndSpace()
        client.staleSelection = NSRange(location: 1, length: 0)
        session.replyForTesting = { [unowned self] _ in
            self.client.staleSelection = nil
            return letter
        }
        XCTAssertEqual(type("t"), [true])
        XCTAssertEqual(poster.posted, 0)
        XCTAssertEqual(client.string, "我hello t")
        XCTAssertEqual(client.markedString, " t")
    }

    /// The word is committed, the space after it shown as marked text, and
    /// Backspace takes the word back (english_space "shown" with
    /// backspace_takes_back): the one answer that deletes while marked text shows.
    private func takeBackWhileASpaceIsShown() -> EngineReply {
        var word = EngineReply()
        word.handled = true
        word.commit = "hello"
        word.preedit = .init(text: " ", caret: 1)
        session.replyForTesting = { _ in word }
        XCTAssertTrue(press(Keys.space))
        XCTAssertEqual(client.string, "我hello ")
        XCTAssertEqual(client.markedString, " ")
        var back = EngineReply()
        back.handled = true
        back.deleteBefore = 5
        back.preedit = .init(text: "hello", caret: 5)
        return back
    }

    func testTakingBackWhileMarkedTextShowsUsesNoRangeTheAppMayNotHaveCaughtUpWith() {
        client = FakeTextClient("我")
        client.removesMarkedTextLate = true
        let back = takeBackWhileASpaceIsShown()
        session.replyForTesting = { _ in back }
        XCTAssertTrue(press(Keys.backspace))
        XCTAssertEqual(client.rangesWhileMarked, 0)
        XCTAssertEqual(poster.posted, 5, "the text read still has the space: Backspace keys instead")

        client.catchUp()
        for _ in 0..<5 {
            XCTAssertFalse(press(Keys.backspace), "the sent keys go to the app")
            client.deleteBackward()
        }
        scheduler.runAll()
        XCTAssertEqual(client.string, "我hello")
        XCTAssertEqual(client.markedString, "hello")
        XCTAssertEqual(client.rangesWhileMarked, 0)
    }

    func testTakingBackWhileMarkedTextShowsInAnAppThatRemovesItAtOnce() {
        client = FakeTextClient("我")
        let back = takeBackWhileASpaceIsShown()
        session.replyForTesting = { _ in back }
        XCTAssertTrue(press(Keys.backspace))
        XCTAssertEqual(poster.posted, 0)
        XCTAssertEqual(client.rangesWhileMarked, 0)
        XCTAssertEqual(client.string, "我hello")
        XCTAssertEqual(client.markedString, "hello")
    }

    // MARK: Modes

    func testDoubleShiftWithoutAnySideInformationInAnEmptyField() {
        client.onSelectMode = { [unowned self] identifier in
            self.session.systemSelectedMode(identifier, client: self.client)
        }
        XCTAssertTrue(engine.setSettings(["left_shift": "double_english", "right_shift": "double_english"]))
        for expected in [EngineReply.Mode.english, .mixed] {
            for _ in 0..<2 {
                _ = session.handle(Keys.flagsChanged(0, flags: Keys.shiftFlag), client: client)
                now += 75
                _ = session.handle(Keys.flagsChanged(0, flags: 0), client: client)
                now += 400
            }
            XCTAssertEqual(session.reportedMode, expected)
        }
        XCTAssertEqual(client.selectedModes, [InputModes.english, InputModes.mixed])
        XCTAssertEqual(client.string, "")
    }

    func testDoubleShiftIgnoresDuplicateEdgesButNeverCountsAHoldOrAChord() {
        client.onSelectMode = { [unowned self] identifier in
            self.session.systemSelectedMode(identifier, client: self.client)
        }
        XCTAssertTrue(engine.setSettings(["left_shift": "double_english", "right_shift": "double_english"]))
        for (code, bit) in [(Keys.leftShift, Keys.leftShiftBit), (Keys.rightShift, Keys.rightShiftBit)] {
            let down = Keys.flagsChanged(code, flags: Keys.shiftFlag | bit)
            let up = Keys.flagsChanged(code, flags: 0)
            for _ in 0..<2 {
                _ = session.handle(down, client: client)
                now += 1
                _ = session.handle(down, client: client)
                now += 60
                _ = session.handle(up, client: client)
                now += 1
                _ = session.handle(up, client: client)
                now += 135
            }
            XCTAssertEqual(session.reportedMode, code == Keys.leftShift ? .english : .mixed)
            now += 650
        }
        tapShift(Keys.leftShift)
        now += 70
        let held = Keys.flagsChanged(Keys.leftShift, flags: Keys.shiftFlag | Keys.leftShiftBit)
        _ = session.handle(held, client: client)
        now += 700
        _ = session.handle(held, client: client)
        now += 40
        _ = session.handle(Keys.flagsChanged(Keys.leftShift, flags: 0), client: client)
        XCTAssertEqual(client.selectedModes, [InputModes.english, InputModes.mixed])
    }


    func testShiftSideMayArriveOnReleaseAndRepeatMayLackTheKeyCode() {
        XCTAssertTrue(engine.setSettings(["left_shift": "double_english", "right_shift": "double_english"]))
        for (i, code) in [Keys.leftShift, Keys.rightShift, Keys.rightShift].enumerated() {
            _ = session.handle(Keys.flagsChanged(0, flags: Keys.shiftFlag), client: client)
            now += 70
            _ = session.handle(Keys.flagsChanged(code, flags: 0), client: client)
            now += 80
            if i < 2 { XCTAssertEqual(session.reportedMode, .mixed) }
        }
        XCTAssertEqual(session.reportedMode, .english)
        for _ in 0..<2 {
            let flags = Keys.shiftFlag | Keys.leftShiftBit
            _ = session.handle(Keys.flagsChanged(Keys.leftShift, flags: flags), client: client)
            now += 1
            _ = session.handle(Keys.flagsChanged(0, flags: flags | 0x100), client: client)
            now += 65
            _ = session.handle(Keys.flagsChanged(Keys.leftShift, flags: 0), client: client)
            now += 65
        }
        XCTAssertEqual(session.reportedMode, .mixed)
    }

    func testDoubleTapIsPerSideAndAChordInterruptsIt() {
        XCTAssertTrue(engine.setSettings(["left_shift": "double_english", "right_shift": "double_english"]))
        tapShift(Keys.leftShift)
        now += 100
        tapShift(Keys.rightShift)
        XCTAssertEqual(session.reportedMode, .mixed)
        XCTAssertTrue(client.selectedModes.isEmpty)
        now += 80
        tapShift(Keys.rightShift)
        XCTAssertEqual(session.reportedMode, .english)
        now += 80
        tapShift(Keys.leftShift)
        _ = session.handle(Keys.character("A", flags: Keys.shiftFlag), client: client)
        _ = session.handle(Keys.flagsChanged(Keys.leftShift, flags: 0), client: client)
        now += 80
        tapShift(Keys.leftShift)
        XCTAssertEqual(session.reportedMode, .english)
        now += 80
        tapShift(Keys.leftShift)
        XCTAssertEqual(session.reportedMode, .mixed)
    }

    func testLoneLeftShiftIsEnglishAndShowsItsIcon() {
        tapShift(Keys.leftShift)
        XCTAssertEqual(session.reportedMode, .english)
        XCTAssertEqual(client.selectedModes, [InputModes.english])
        XCTAssertEqual(type("ab"), [false, false], "English typing goes straight to the app")
        XCTAssertEqual(client.calls, [])

        tapShift(Keys.leftShift)
        XCTAssertEqual(session.reportedMode, .mixed)
        XCTAssertEqual(client.selectedModes, [InputModes.english])
        XCTAssertEqual(type("a"), [true])
    }

    func testShiftHeldForALetterIsNotALoneTap() {
        _ = session.handle(Keys.flagsChanged(Keys.leftShift, flags: Keys.shiftFlag | Keys.leftShiftBit), client: client)
        _ = session.handle(Keys.character("A", flags: Keys.shiftFlag | Keys.leftShiftBit), client: client)
        _ = session.handle(Keys.flagsChanged(Keys.leftShift, flags: 0), client: client)
        XCTAssertEqual(session.reportedMode, .mixed)
        XCTAssertEqual(client.markedString, "A")
        XCTAssertEqual(client.selectedModes, [])
    }

    func testTheSystemAnsweringAModeRequestChangesNothing() {
        client.onSelectMode = { [unowned self] identifier in
            self.session.systemSelectedMode(identifier, client: self.client)
        }
        tapShift(Keys.leftShift)
        XCTAssertEqual(client.selectedModes, [InputModes.english])
        XCTAssertEqual(session.reportedMode, .english)

        tapShift(Keys.leftShift)
        XCTAssertEqual(client.selectedModes, [InputModes.english, InputModes.mixed])
        XCTAssertEqual(session.reportedMode, .mixed)
    }

    func testLoneRightShiftGoesToTheNextWayOfTyping() {
        tapShift(Keys.rightShift)
        XCTAssertEqual(session.reportedMode, .english)
        XCTAssertEqual(client.selectedModes, [InputModes.english])
        tapShift(Keys.rightShift)
        XCTAssertEqual(session.reportedMode, .mixed)
        XCTAssertEqual(client.selectedModes, [InputModes.english], "the system never moved: nothing to ask")
    }

    func testPickingChineseInTheInputMenuLeavesEnglish() {
        tapShift(Keys.leftShift)
        XCTAssertEqual(session.reportedMode, .english)
        // The system answers the request for the English icon: not a pick.
        session.systemSelectedMode(InputModes.english, client: client)
        XCTAssertEqual(session.reportedMode, .english)
        client.selectedModes = []

        session.systemSelectedMode(InputModes.mixed, client: client)
        XCTAssertEqual(session.reportedMode, .mixed)
        XCTAssertEqual(client.selectedModes, [], "the system already shows that entry")
    }

    func testTheSystemRepeatingTheSameModeDoesNothing() {
        tapShift(Keys.leftShift)
        client.selectedModes = []
        // Every focus change repeats the entry that is already selected.
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        session.systemSelectedMode(InputModes.mixed, client: client)
        XCTAssertEqual(session.reportedMode, .english)
        XCTAssertEqual(client.selectedModes, [], "and the request is not repeated")
    }

    func testSessionStartedWhileTheEnglishEntryIsSelectedPutsTheIconBack() {
        session = makeSession(mode: InputModes.english)
        XCTAssertEqual(session.reportedMode, .mixed)
        session.activate(client: client, systemModeIdentifier: InputModes.english)
        XCTAssertEqual(client.selectedModes, [InputModes.mixed])
    }

    func testLosingFocusNeverAsksForAMode() {
        // The engine reports "mixed" again once the text is finished, while the
        // system still shows the English entry.
        tapShift(Keys.rightShift)
        client.onSelectMode = nil
        session.systemSelectedMode(InputModes.english, client: client)
        tapShift(Keys.rightShift)
        XCTAssertEqual(session.reportedMode, .mixed)
        client.selectedModes = []
        session.finish(client: client)
        XCTAssertEqual(client.selectedModes, [])
    }

    func testFocusWhileAnotherInputSourceIsSelectedAsksForNothing() {
        tapShift(Keys.leftShift)
        client.selectedModes = []
        session.activate(client: client, systemModeIdentifier: nil)
        XCTAssertEqual(client.selectedModes, [])
    }

    func testCapsLockIsEnglishWhileOn() {
        XCTAssertFalse(session.handle(Keys.flagsChanged(Keys.capsLock, flags: Keys.capsFlag), client: client))
        XCTAssertEqual(session.reportedMode, .english)
        XCTAssertFalse(session.handle(Keys.character("A", flags: Keys.capsFlag), client: client))
        XCTAssertFalse(session.handle(Keys.flagsChanged(Keys.capsLock, flags: 0), client: client))
        XCTAssertEqual(session.reportedMode, .mixed)
    }

    // MARK: No engine

    func testWithoutAnEngineEveryKeyGoesToTheApp() {
        session = makeSession(mode: InputModes.mixed, engine: .some(nil))
        XCTAssertFalse(session.isAvailable)
        XCTAssertEqual(type("abc"), [false, false, false])
        XCTAssertFalse(press(Keys.space))
        XCTAssertFalse(press(Keys.backspace))
        tapShift(Keys.leftShift)
        session.finish(client: client)
        session.choose(index: 0, client: client)
        session.systemSelectedMode(InputModes.english, client: client)
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        XCTAssertEqual(client.calls, [])
        XCTAssertEqual(client.selectedModes, [])
        XCTAssertNil(display.list)
    }
}
