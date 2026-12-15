import AppKit
import XCTest

@testable import HohoTypeKit

final class TypingStateTests: XCTestCase {
    func testLabels() {
        XCTAssertEqual(TypingState(mode: .mixed, punctuation: .full).label, "中 全")
        XCTAssertEqual(TypingState(mode: .mixed, punctuation: .half).label, "中 半")
        XCTAssertEqual(TypingState(mode: .english, punctuation: .half).label, "英 半")
    }

    func testMarksForEveryWayOfTyping() {
        let marks = [
            TypingState(mode: .mixed, punctuation: .half),
            TypingState(mode: .mixed, punctuation: .half, only: .quick),
            TypingState(mode: .mixed, punctuation: .half, only: .cangjie),
            TypingState(mode: .mixed, punctuation: .half, only: .jyutping),
            TypingState(mode: .mixed, punctuation: .half, only: .pinyin),
            TypingState(mode: .english, punctuation: .half),
        ].map(\.modeMark)
        XCTAssertEqual(marks, ["中", "速", "倉", "粵", "拼", "英"])
        XCTAssertEqual(TypingState(mode: .mixed, punctuation: .full, only: .quick).label, "速 全")
        // One reading only belongs to mixed typing.
        XCTAssertNil(TypingState(mode: .english, punctuation: .half, only: .quick).only)
        XCTAssertEqual(TypingState(mode: .english, punctuation: .half, only: .quick).modeMark, "英")
    }

    func testTheAnswerCarriesPunctuation() throws {
        let reply = try XCTUnwrap(EngineReply.parse(Data(
            #"{"handled":false,"highlighted":0,"page":0,"page_count":0,"mode":"english","punctuation":"half"}"#
                .utf8)))
        XCTAssertEqual(reply.punctuation, .half)
        XCTAssertEqual(reply.mode, .english)
        XCTAssertNil(EngineReply.parse(Data(#"{"punctuation":"wide"}"#.utf8))?.punctuation)
        // -1: nothing highlighted.
        let none = try XCTUnwrap(EngineReply.parse(Data(
            #"{"handled":true,"candidates":[{"label":"1","text":"日本語","note":""}],"highlighted":-1,"page":0,"page_count":1,"mode":"english","punctuation":"half"}"#
                .utf8)))
        XCTAssertNil(none.highlighted)
        XCTAssertEqual(none.candidates.count, 1)
    }
}

final class StatusPlacementTests: XCTestCase {
    private let screen = CGRect(x: 0, y: 0, width: 1440, height: 900)
    private let badge = CGSize(width: 50, height: 28)
    private let caret = CGRect(x: 200, y: 500, width: 2, height: 18)

    private func frame(_ caret: CGRect?, candidates: CGRect? = nil) -> CGRect {
        CGRect(
            origin: StatusPlacement.origin(caret: caret, badge: badge, screen: screen, candidates: candidates),
            size: badge)
    }

    func testAboveTheCaretLine() {
        let result = frame(caret)
        XCTAssertEqual(result.minX, caret.minX)
        XCTAssertEqual(result.minY, caret.maxY + StatusPlacement.gap)
    }

    func testClearOfACandidateWindowBelow() {
        let candidates = CGRect(
            origin: PanelPlacement.origin(caret: caret, panel: CGSize(width: 200, height: 260), screen: screen),
            size: CGSize(width: 200, height: 260))
        let result = frame(caret, candidates: candidates)
        XCTAssertFalse(result.intersects(candidates))
        XCTAssertFalse(result.intersects(caret), "the text being typed is on the caret's line")
    }

    func testBelowWhenTheCandidateWindowIsAbove() {
        // Caret near the bottom: the candidate window goes above it.
        let low = CGRect(x: 200, y: 40, width: 2, height: 18)
        let size = CGSize(width: 200, height: 260)
        let candidates = CGRect(origin: PanelPlacement.origin(caret: low, panel: size, screen: screen), size: size)
        XCTAssertGreaterThan(candidates.minY, low.maxY)
        let result = frame(low, candidates: candidates)
        XCTAssertFalse(result.intersects(candidates))
        XCTAssertFalse(result.intersects(low))
        XCTAssertLessThan(result.maxY, low.minY)
    }

    func testBesideTheCandidateWindowWhenNeitherSideIsFree() {
        // Caret at the very top, candidate window below, no room above.
        let top = CGRect(x: 200, y: 880, width: 2, height: 18)
        let candidates = CGRect(x: 200, y: 600, width: 200, height: 276)
        let result = frame(top, candidates: candidates)
        XCTAssertFalse(result.intersects(candidates))
        XCTAssertTrue(screen.contains(result))
    }

    func testNoCaretGoesToTheScreensBottomLeft() {
        let other = CGRect(x: 1440, y: 0, width: 1920, height: 1080)
        let origin = StatusPlacement.origin(caret: nil, badge: badge, screen: other, candidates: nil)
        XCTAssertEqual(origin, CGPoint(x: 1440 + StatusPlacement.cornerMargin, y: StatusPlacement.cornerMargin))
    }

    func testStaysOnTheScreen() {
        let corner = CGRect(x: 1439, y: 890, width: 2, height: 18)
        XCTAssertTrue(screen.contains(frame(corner)))
    }

    func testBadgeSizeFollowsTheText() {
        let metrics = BadgeMetrics()
        let state = TypingState(mode: .english, punctuation: .half)
        let measure = { (string: String, _: BadgeTextRole) in CGSize(width: CGFloat(string.count) * 15, height: 20) }
        // The tag: padding, the mode, a gap, the width; one line of 15pt at 1.2.
        XCTAssertEqual(
            StatusView.size(of: state, style: .tag, measure: measure),
            CGSize(
                width: 2 * metrics.tagPadding.width + 15 + metrics.tagGap + 15,
                height: metrics.tagLineHeight + 2 * metrics.tagPadding.height))
        // The card: the mode's square, a gap, the width.
        XCTAssertEqual(
            StatusView.size(of: state, style: .card, measure: measure),
            CGSize(
                width: metrics.cardPaddingLeading + metrics.cardSquare + metrics.cardGap + 15
                    + metrics.cardPaddingTrailing,
                height: metrics.cardSquare + 2 * metrics.cardPaddingVertical))
        XCTAssertEqual(StatusView.size(of: state, style: .tag, measure: measure).height, 28)
        XCTAssertEqual(StatusView.size(of: state, style: .card, measure: measure).height, 34)
    }
}

/// When the status badge appears and what it says, through the stand-in engine.
final class StatusTests: XCTestCase {
    private var engine: Engine!
    private var client: FakeTextClient!
    private var display: FakeDisplay!
    private var status: FakeStatus!
    private var now: UInt64 = 1_700_000_000_000
    private var session: ClientSession!

    override func setUpWithError() throws {
        engine = try makeStubEngine()
        client = FakeTextClient()
        display = FakeDisplay()
        status = FakeStatus()
        session = makeSession(mode: InputModes.mixed)
    }

    private func makeSession(mode: String, engine: Engine? = nil) -> ClientSession {
        ClientSession(
            engine: engine ?? self.engine, systemModeIdentifier: mode, display: display, status: status,
            keyPoster: FakeKeyPoster(), clock: { [unowned self] in self.now }, schedule: { _, _ in {} })
    }

    private func tapShift(_ keyCode: UInt16) {
        let bit = keyCode == Keys.leftShift ? Keys.leftShiftBit : Keys.rightShiftBit
        _ = session.handle(Keys.flagsChanged(keyCode, flags: Keys.shiftFlag | bit), client: client)
        now += 80
        _ = session.handle(Keys.flagsChanged(keyCode, flags: 0), client: client)
    }

    @discardableResult
    private func control(_ character: String) -> Bool {
        session.handle(Keys.character(character, flags: Keys.controlFlag), client: client)
    }

    private func type(_ letters: String) {
        for letter in letters { _ = session.handle(Keys.character(String(letter)), client: client) }
    }

    // MARK: When it shows

    func testDoubleShiftUsesOnlyTheSystemIndicatorInBothDirections() {
        client.showsInputSourceIndicator = true
        XCTAssertTrue(engine.setSettings(["left_shift": "double_english", "right_shift": "double_english"]))
        client.onSelectMode = { [unowned self] identifier in
            self.session.systemSelectedMode(identifier, client: self.client)
            self.session.activate(client: self.client, systemModeIdentifier: identifier)
        }
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        for side in [Keys.leftShift, Keys.rightShift] {
            tapShift(side)
            now += 100
            tapShift(side)
            now += 600
        }
        XCTAssertEqual(client.selectedModes, [InputModes.english, InputModes.mixed])
        XCTAssertEqual(session.reportedMode, .mixed)
        XCTAssertEqual(status.labels, [])
        XCTAssertEqual(client.string, "")
    }

    func testSourceChangeClearsOldBadgeButDoesNotMutePunctuationOrReadings() {
        client.showsInputSourceIndicator = true
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        XCTAssertTrue(control("."))
        XCTAssertEqual(status.labels, ["中 全"])
        let hides = status.hideCount
        tapShift(Keys.leftShift)
        XCTAssertGreaterThan(status.hideCount, hides)
        XCTAssertEqual(status.labels, ["中 全"])
        session.systemSelectedMode(InputModes.english, client: client)
        session.systemSelectedMode(InputModes.mixed, client: client)
        XCTAssertEqual(status.labels, ["中 全"])
        XCTAssertTrue(control("."))
        session.replyForTesting = answerOnly { .quick }
        tapShift(Keys.leftShift)
        XCTAssertEqual(status.labels, ["中 全", "中 自", "速 半"])
    }

    func testNewEnglishFieldDoesNotRedrawTheSystemIndicator() {
        client.showsInputSourceIndicator = true
        session.chooseMode(.english, client: client)
        session.systemSelectedMode(InputModes.english, client: client)
        let second = makeSession(mode: InputModes.english)
        second.activate(client: client, systemModeIdentifier: InputModes.english)
        XCTAssertEqual(second.reportedMode, .english)
        XCTAssertEqual(client.selectedModes, [InputModes.english])
        XCTAssertTrue(status.shown.isEmpty)
    }

    func testRightShiftShowsEnglishAndBack() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        XCTAssertEqual(status.labels, [], "focus in mixed typing shows nothing")
        tapShift(Keys.rightShift)
        XCTAssertEqual(status.labels, ["英 半"])
        XCTAssertEqual(status.shown.last?.caret, client.caret)
        tapShift(Keys.rightShift)
        XCTAssertEqual(status.labels, ["英 半", "中 半"])
    }

    /// What the engine answers while mixed typing uses `only`.
    private func answerOnly(_ only: @escaping () -> EngineReply.Only?) -> (KeyInput) -> EngineReply? {
        { _ in
            var reply = EngineReply()
            reply.mode = .mixed
            reply.punctuation = .half
            reply.only = only()
            return reply
        }
    }

    func testOneReadingOnlyShowsWhenItChanges() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        var only: EngineReply.Only? = .quick
        session.replyForTesting = answerOnly { only }
        tapShift(Keys.leftShift)
        XCTAssertEqual(status.labels, ["速 半"], "mode and punctuation are the same; the reading is not")
        XCTAssertEqual(session.state?.only, .quick)
        XCTAssertEqual(session.reportedMode, .mixed)
        only = .pinyin
        tapShift(Keys.leftShift)
        XCTAssertEqual(status.labels, ["速 半", "拼 半"])
        only = nil
        tapShift(Keys.leftShift)
        XCTAssertEqual(status.labels, ["速 半", "拼 半", "中 半"])
        XCTAssertNil(session.state?.only)
    }

    func testChoosingMixedLeavesOneReadingOnly() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        session.replyForTesting = answerOnly { .cangjie }
        tapShift(Keys.leftShift)
        XCTAssertEqual(status.labels, ["倉 半"])
        session.replyForTesting = nil
        session.chooseMode(.mixed, client: client)
        XCTAssertNil(session.state?.only, "the engine is told: every reading again")
        XCTAssertEqual(status.labels, ["倉 半", "中 半"])
    }

    func testLeftShiftShowsEnglish() {
        tapShift(Keys.leftShift)
        tapShift(Keys.leftShift)
        XCTAssertEqual(status.labels, ["英 半", "中 半"])
    }

    func testTypingDoesNotShowIt() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        type("nei")
        _ = session.handle(Keys.special(Keys.space), client: client)
        XCTAssertEqual(status.labels, [])
    }

    func testControlDotTurnsFullWidthOnAndOff() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        XCTAssertTrue(control("."), "the engine used Control+.")
        XCTAssertEqual(status.labels, ["中 全"])
        XCTAssertTrue(session.fullWidthPunctuation)
        XCTAssertEqual(client.calls, [], "nothing reached the field")

        type("a")
        _ = session.handle(Keys.character(","), client: client)
        XCTAssertEqual(client.string, "測試，")

        XCTAssertTrue(control("."))
        XCTAssertEqual(status.labels, ["中 全", "中 自"])
    }

    func testFocusAfterAChangeElsewhereShowsIt() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        XCTAssertTrue(engine.setSettings(["punctuation": "full"]))
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        XCTAssertEqual(status.labels, ["中 全"])
    }

    func testPickingAnEntryInTheInputMenuShowsIt() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        tapShift(Keys.leftShift)
        session.systemSelectedMode(InputModes.english, client: client)
        XCTAssertEqual(status.labels, ["英 半"], "the system's echo shows nothing more")
        session.systemSelectedMode(InputModes.mixed, client: client)
        XCTAssertEqual(status.labels, ["英 半", "中 半"], "shown once")
        session.systemSelectedMode(InputModes.mixed, client: client)
        XCTAssertEqual(status.labels.count, 2, "the system repeating the entry is not a switch")
    }

    func testTheSystemAnsweringARequestShowsNothingMore() {
        client.onSelectMode = { [unowned self] identifier in
            self.session.systemSelectedMode(identifier, client: self.client)
        }
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        tapShift(Keys.rightShift)
        XCTAssertEqual(status.labels, ["英 半"])
    }

    func testLosingFocusShowsNothing() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        tapShift(Keys.rightShift)
        type("ne")
        let count = status.shown.count
        session.finish(client: client)
        XCTAssertEqual(status.shown.count, count)
    }

    // MARK: Control and Command

    func testControlKeysTheEngineDoesNotUseGoToTheApp() {
        type("ne")
        XCTAssertFalse(control("a"))
        XCTAssertEqual(client.markedString, "ne")
    }

    func testCommandIsNeverKept() {
        XCTAssertFalse(session.handle(
            Keys.character(".", flags: Keys.commandFlag | Keys.controlFlag), client: client))
        XCTAssertFalse(session.handle(Keys.character(".", flags: Keys.commandFlag), client: client))
        XCTAssertFalse(session.fullWidthPunctuation)
    }

    // MARK: hoho type's own menu

    func testChoosingMixedLeavesEnglish() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        tapShift(Keys.leftShift)
        XCTAssertEqual(session.reportedMode, .english)
        session.chooseMode(.mixed, client: client)
        XCTAssertEqual(session.reportedMode, .mixed)
    }

    func testFullWidthFromTheMenu() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        session.setFullWidthPunctuation(true, client: client)
        XCTAssertEqual(engine.settings()["punctuation"] as? String, "full")
        XCTAssertEqual(status.labels, ["中 全"])
        XCTAssertTrue(session.fullWidthPunctuation)

        // Control+. switches the same setting and keeps it.
        control(".")
        XCTAssertFalse(session.fullWidthPunctuation)
        XCTAssertEqual(engine.settings()["punctuation"] as? String, "half")
        session.setFullWidthPunctuation(true, client: client)
        XCTAssertTrue(session.fullWidthPunctuation)
    }

    func testEnglishIsAlwaysHalfWidthAndCannotBeChosen() {
        XCTAssertTrue(engine.setSettings(["punctuation": "full"]))
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        session.chooseMode(.english, client: client)
        XCTAssertEqual(status.labels.last, "英 半")
        XCTAssertFalse(session.canChoosePunctuation)
        session.setFullWidthPunctuation(false, client: client)
        XCTAssertEqual(engine.settings()["punctuation"] as? String, "full", "nothing changed")
    }

    func testChoosingEnglishInTheMenu() {
        var asked: [String] = []
        client.onSelectMode = { [unowned self] identifier in
            asked.append(identifier)
            self.session.systemSelectedMode(identifier, client: self.client)
        }
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        type("ne")
        session.chooseMode(.english, client: client)
        XCTAssertEqual(session.reportedMode, .english)
        XCTAssertEqual(client.string, "ne", "what was being typed is finished")
        XCTAssertEqual(asked, [InputModes.english], "the menu bar icon follows")
        XCTAssertEqual(status.labels, ["英 半"])
        XCTAssertFalse(session.handle(Keys.character("a"), client: client), "letters go to the app")

        session.chooseMode(.english, client: client)
        XCTAssertEqual(status.labels.count, 1, "already there: nothing happens")
        session.chooseMode(.mixed, client: client)
        XCTAssertEqual(session.reportedMode, .mixed, "mixed leaves English")
        XCTAssertEqual(asked, [InputModes.english, InputModes.mixed])
    }

    // MARK: The way of typing belongs to the engine

    func testANewFieldKeepsTheWayOfTyping() {
        client.onSelectMode = { [unowned self] identifier in
            self.session.systemSelectedMode(identifier, client: self.client)
        }
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        tapShift(Keys.rightShift)
        XCTAssertEqual(session.reportedMode, .english)

        // Another field gets focus; the system shows the English entry only
        // because the shell asked for it (the icon).
        let other = FakeTextClient()
        let second = makeSession(mode: InputModes.english)
        second.activate(client: other, systemModeIdentifier: InputModes.english)
        XCTAssertEqual(second.reportedMode, .english)
        XCTAssertEqual(other.selectedModes, [], "no request: the icon is right")

        // Still the right Shift's English: the next tap goes back to mixed.
        session = second
        let first = client
        client = other
        client.onSelectMode = { [unowned self] identifier in
            self.session.systemSelectedMode(identifier, client: self.client)
        }
        tapShift(Keys.rightShift)
        XCTAssertEqual(session.reportedMode, .mixed)
        _ = first
    }

    func testFocusAfterAnotherFieldChangedTheModeCommitsWhatWasTyped() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        type("ne")
        // Another field turns on English (the field here never lost focus as
        // far as the engine knows).
        let second = makeSession(mode: InputModes.mixed)
        second.chooseMode(.english, client: FakeTextClient())
        session.activate(client: client, systemModeIdentifier: InputModes.english)
        XCTAssertEqual(client.string, "ne")
        XCTAssertNil(client.marked)
        XCTAssertEqual(session.reportedMode, .english)
        XCTAssertEqual(status.labels.last, "英 半")
    }

    func testTheEnglishEntryFromTheSystemIsOnlyThePicture() {
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        session.systemSelectedMode(InputModes.english, client: client)
        XCTAssertEqual(session.reportedMode, .mixed)
        XCTAssertEqual(client.selectedModes, [InputModes.mixed], "the icon is put back")
    }
}

/// The menu bar icon: the shell asks the system for the entry that matches the
/// engine's mode, and the system answers by telling which entry is selected.
/// Its answers can come late; they must never switch the engine.
final class ModeRequestTests: XCTestCase {
    private var engine: Engine!
    private var client: FakeTextClient!
    private var now: UInt64 = 1_700_000_000_000
    private var session: ClientSession!

    override func setUpWithError() throws {
        engine = try makeStubEngine()
        client = FakeTextClient()
        session = ClientSession(
            engine: engine, systemModeIdentifier: InputModes.mixed, display: FakeDisplay(),
            keyPoster: FakeKeyPoster(), clock: { [unowned self] in self.now }, schedule: { _, _ in {} })
    }

    private func tapShift(_ keyCode: UInt16) {
        let bit = keyCode == Keys.leftShift ? Keys.leftShiftBit : Keys.rightShiftBit
        _ = session.handle(Keys.flagsChanged(keyCode, flags: Keys.shiftFlag | bit), client: client)
        now += 80
        _ = session.handle(Keys.flagsChanged(keyCode, flags: 0), client: client)
    }

    func testALateAnswerDoesNotSwitchTheEngine() {
        // Right Shift twice, quickly; the system answers the first request after both.
        tapShift(Keys.rightShift)
        tapShift(Keys.rightShift)
        XCTAssertEqual(session.reportedMode, .mixed)
        XCTAssertEqual(client.selectedModes, [InputModes.english])

        session.systemSelectedMode(InputModes.english, client: client)
        XCTAssertEqual(session.reportedMode, .mixed, "the late answer is not the user's choice")
        XCTAssertEqual(client.selectedModes, [InputModes.english, InputModes.mixed], "the icon is put right once")

        session.systemSelectedMode(InputModes.mixed, client: client)
        XCTAssertEqual(client.selectedModes, [InputModes.english, InputModes.mixed], "and that is the end")
        tapShift(Keys.rightShift)
        XCTAssertEqual(session.reportedMode, .english, "the engine is still in mixed typing")
    }

    func testRightShiftThereAndBackWithTheSystemAnsweringAtOnce() {
        client.onSelectMode = { [unowned self] identifier in
            self.session.systemSelectedMode(identifier, client: self.client)
        }
        for _ in 0..<3 {
            tapShift(Keys.rightShift)
            XCTAssertEqual(session.reportedMode, .english)
            tapShift(Keys.rightShift)
            XCTAssertEqual(session.reportedMode, .mixed)
        }
        XCTAssertEqual(client.selectedModes.count, 6, "one request per change, no back and forth")
    }

    func testAnAnswerLongAfterNeverMakesEnglishTheUsersChoice() {
        tapShift(Keys.rightShift)
        tapShift(Keys.rightShift)
        now += ClientSession.requestEchoTimeoutMs + 1000
        session.systemSelectedMode(InputModes.english, client: client)
        XCTAssertEqual(session.reportedMode, .mixed, "English is not in the input menu to be picked")
    }
}
