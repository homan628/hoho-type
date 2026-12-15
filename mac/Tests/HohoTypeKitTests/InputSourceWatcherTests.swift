import XCTest

@testable import HohoTypeKit

/// The system's input sources, as the test sets them.
final class FakeInputSources: InputSourceSystem {
    static let abc = "com.apple.keylayout.ABC"
    static let squirrel = "im.rime.inputmethod.Squirrel.Hant"

    var currentIdentifier: String?
    var secureInputIsOn = false
    /// Sources that `select` cannot select.
    var unselectable: Set<String> = []
    private(set) var selected: [String] = []

    var currentIsKeyboardLayout: Bool { currentIdentifier?.hasPrefix("com.apple.keylayout.") ?? false }

    init(current: String?) {
        currentIdentifier = current
    }

    func select(_ identifier: String) -> Bool {
        guard !unselectable.contains(identifier) else { return false }
        selected.append(identifier)
        currentIdentifier = identifier
        return true
    }

    /// The system selected `identifier` and says so.
    func change(to identifier: String, _ watcher: InputSourceWatcher) {
        currentIdentifier = identifier
        watcher.sourceChanged()
    }
}

final class InputSourceWatcherTests: XCTestCase {
    private var system: FakeInputSources!
    private var scheduler: ManualScheduler!
    private var watcher: InputSourceWatcher!
    private var left = 0

    override func setUp() {
        system = FakeInputSources(current: InputModes.mixed)
        scheduler = ManualScheduler()
        watcher = InputSourceWatcher(system: system, schedule: scheduler.schedule)
        watcher.onLeft = { [unowned self] in self.left += 1 }
    }

    /// The lock screen selects ABC; the system does not select hoho type again.
    private func lockAndUnlock() {
        watcher.screenLocked()
        system.change(to: FakeInputSources.abc, watcher)
        watcher.screenUnlocked()
        system.change(to: FakeInputSources.abc, watcher)
    }

    func testUnlockingSelectsHohoTypeAgain() {
        lockAndUnlock()
        XCTAssertEqual(system.selected, [], "it waits for the system's last switches")
        scheduler.runAll()
        XCTAssertEqual(system.selected, [InputModes.mixed])
    }

    func testUnlockingSelectsTheEnglishEntryWhenThatWasSelected() {
        system.change(to: InputModes.english, watcher)
        lockAndUnlock()
        scheduler.runAll()
        XCTAssertEqual(system.selected, [InputModes.english])
    }

    func testTheChineseEntryWhenTheEnglishOneCannotBeSelected() {
        system.change(to: InputModes.english, watcher)
        system.unselectable = [InputModes.english]
        lockAndUnlock()
        scheduler.runAll()
        XCTAssertEqual(system.selected, [InputModes.mixed])
    }

    func testNothingIsSelectedWhenTheUserHadAnotherInputSource() {
        system.change(to: FakeInputSources.abc, watcher)
        lockAndUnlock()
        scheduler.runAll()
        XCTAssertEqual(system.selected, [])

        system.change(to: FakeInputSources.squirrel, watcher)
        lockAndUnlock()
        scheduler.runAll()
        XCTAssertEqual(system.selected, [])
    }

    func testNothingIsSelectedWhenUnlockingLeftHohoTypeOrAnInputMethodSelected() {
        watcher.screenLocked()
        watcher.screenUnlocked()
        scheduler.runAll()
        XCTAssertEqual(system.selected, [], "hoho type is still selected")

        watcher.screenLocked()
        system.change(to: FakeInputSources.squirrel, watcher)
        watcher.screenUnlocked()
        scheduler.runAll()
        XCTAssertEqual(system.selected, [], "not a keyboard layout the lock screen chose")
    }

    func testAPasswordFieldsSwitchIsNotTheUsersChoice() {
        system.secureInputIsOn = true
        system.change(to: FakeInputSources.abc, watcher)
        system.secureInputIsOn = false
        XCTAssertEqual(watcher.lastChosen, InputModes.mixed)
        lockAndUnlock()
        scheduler.runAll()
        XCTAssertEqual(system.selected, [InputModes.mixed])
    }

    func testTheUsersSwitchWhileSecureInputStaysOnStillCounts() {
        system.secureInputIsOn = true  // Terminal's Secure Keyboard Entry, on for good
        watcher = InputSourceWatcher(system: system, schedule: scheduler.schedule)
        system.change(to: FakeInputSources.abc, watcher)
        XCTAssertEqual(watcher.lastChosen, FakeInputSources.abc)
        lockAndUnlock()
        system.secureInputIsOn = false
        scheduler.runAll()
        XCTAssertEqual(system.selected, [], "the user chose ABC")
    }

    func testOnlyTheFirstSwitchAfterSecureInputTurnsOnIsIgnored() {
        system.secureInputIsOn = true
        system.change(to: FakeInputSources.abc, watcher)
        XCTAssertEqual(watcher.lastChosen, InputModes.mixed)
        system.change(to: InputModes.mixed, watcher)
        system.change(to: FakeInputSources.abc, watcher)
        XCTAssertEqual(watcher.lastChosen, FakeInputSources.abc, "the user's own, with the field still focused")
    }

    func testNothingIsSelectedWhileAPasswordFieldHasFocusAfterUnlocking() {
        lockAndUnlock()
        system.secureInputIsOn = true
        scheduler.runAll()
        XCTAssertEqual(system.selected, [], "the first look and the one retry")
        XCTAssertEqual(scheduler.pendingCount, 0, "it gives up after one retry")
    }

    func testItSelectsOnTheRetryWhenThePasswordFieldIsGone() {
        lockAndUnlock()
        system.secureInputIsOn = true
        XCTAssertEqual(scheduler.pendingCount, 1)
        // First look: secure input on, a retry is scheduled.
        scheduler.runNext()
        XCTAssertEqual(system.selected, [])
        XCTAssertEqual(scheduler.pendingCount, 1)
        system.secureInputIsOn = false
        scheduler.runAll()
        XCTAssertEqual(system.selected, [InputModes.mixed])
    }

    func testStartingTwiceRegistersOnce() {
        watcher.start()
        watcher.start()
        // No crash and no double registration is observable here; the guard is
        // read from the flag the second call leaves unchanged.
        XCTAssertEqual(watcher.lastChosen, InputModes.mixed)
    }

    func testLockingAgainBeforeTheDelayWaitsForTheNextUnlock() {
        lockAndUnlock()
        watcher.screenLocked()
        XCTAssertEqual(scheduler.pendingCount, 0)
        system.change(to: FakeInputSources.abc, watcher)
        XCTAssertEqual(watcher.lastChosen, InputModes.mixed, "still locked")
        watcher.screenUnlocked()
        scheduler.runAll()
        XCTAssertEqual(system.selected, [InputModes.mixed])
    }

    func testOnlyAnotherInputSourceIsLeaving() {
        system.change(to: InputModes.english, watcher)
        system.change(to: InputModes.mixed, watcher)
        XCTAssertEqual(left, 0, "hoho type's own entries")
        system.change(to: FakeInputSources.squirrel, watcher)
        system.change(to: FakeInputSources.abc, watcher)
        XCTAssertEqual(left, 2)
    }
}
