import AppKit
import Carbon
import InputMethodKit
import XCTest

@testable import HohoTypeKit

/// An app's text input as InputMethodKit hands it to the controller.
final class FakeIMKClient: NSObject, IMKTextInput {
    let field = FakeTextClient()

    func insertText(_ string: Any!, replacementRange: NSRange) {
        field.insertText(string as? String ?? "", replacementRange: replacementRange)
    }

    func setMarkedText(_ string: Any!, selectionRange: NSRange, replacementRange: NSRange) {
        let text = string as? NSAttributedString ?? NSAttributedString(string: string as? String ?? "")
        field.setMarkedText(text, selectionRange: selectionRange, replacementRange: replacementRange)
    }

    func selectedRange() -> NSRange { field.selectedRange() }
    func markedRange() -> NSRange { field.markedRange() }

    func attributedSubstring(from range: NSRange) -> NSAttributedString! {
        field.string(in: range).map(NSAttributedString.init(string:))
    }

    func length() -> Int { field.text.length }

    func characterIndex(
        for point: NSPoint, tracking mappingMode: IMKLocationToOffsetMappingMode,
        inMarkedRange: UnsafeMutablePointer<ObjCBool>!
    ) -> Int { 0 }

    func attributes(forCharacterIndex index: Int, lineHeightRectangle lineRect: UnsafeMutablePointer<NSRect>!)
        -> [AnyHashable: Any]! {
        lineRect?.pointee = NSRect(x: 300, y: 400, width: 1, height: 18)
        return [:]
    }

    func validAttributesForMarkedText() -> [Any]! { [] }
    func overrideKeyboard(withKeyboardNamed keyboardUniqueName: String!) {}
    func selectMode(_ modeIdentifier: String!) { field.selectInputMode(modeIdentifier ?? "") }
    func supportsUnicode() -> Bool { true }
    func bundleIdentifier() -> String! { "test.client" }
    func windowLevel() -> CGWindowLevel { 0 }
    func supportsProperty(_ property: TSMDocumentPropertyTag) -> Bool { false }
    func uniqueClientIdentifierString() -> String! { "test" }

    func string(from range: NSRange, actualRange: NSRangePointer!) -> String! {
        field.string(in: range)
    }

    func firstRect(forCharacterRange aRange: NSRange, actualRange: NSRangePointer!) -> NSRect {
        NSRect(x: 300, y: 400, width: 1, height: 18)
    }
}

/// The controller as the system drives it, with a client object in place of an app.
final class InputControllerTests: XCTestCase {
    private var display: FakeDisplay!
    private var client: FakeIMKClient!
    private var controller: HohoInputController!

    override func setUpWithError() throws {
        display = FakeDisplay()
        AppContext.shared.display = display
        AppContext.shared.status = FakeStatus()
        // Not the input source selected on this Mac.
        AppContext.shared.readSystemMode = { InputModes.mixed }
        AppContext.shared.keyPoster = FakeKeyPoster()
        AppContext.shared.engine = try makeStubEngine()
        client = FakeIMKClient()
        controller = try XCTUnwrap(HohoInputController(server: nil, delegate: nil, client: nil))
    }

    override func tearDown() {
        controller = nil
        AppContext.shared.engine = nil
        AppContext.shared.engineError = nil
    }

    private func keyDown(_ characters: String, keyCode: UInt16, flags: NSEvent.ModifierFlags = []) throws
        -> NSEvent {
        try XCTUnwrap(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0,
            context: nil, characters: characters, charactersIgnoringModifiers: characters,
            isARepeat: false, keyCode: keyCode))
    }

    func testSetupWaitsForAnIdleActiveClientAndOnlyPresentsOnce() throws {
        let id = "hoho.welcome.tests." + UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: id))
        let gate = WelcomeGate(defaults: defaults)
        gate.prepare(existing: false)
        let context = AppContext.shared
        let original = context.welcome
        defer {
            context.welcome = original
            defaults.removePersistentDomain(forName: id)
        }
        var secure = true
        var opened = 0
        context.welcome = WelcomeWindow(defaults: defaults, allowed: { _ in !secure }, present: { _ in
            opened += 1
            gate.finish()
        })
        func drain() {
            let done = expectation(description: "process activation")
            DispatchQueue.main.async { done.fulfill() }
            wait(for: [done], timeout: 1)
        }
        controller.activateServer(client)
        drain()
        secure = false
        controller.activateServer(client)
        controller.deactivateServer(client)
        drain()
        controller.activateServer(client)
        _ = controller.handle(try keyDown("n", keyCode: 45), client: client)
        drain()
        controller.deactivateServer(client)
        controller.activateServer(client)
        context.readSystemMode = { nil }
        drain()
        XCTAssertEqual(opened, 0)
        XCTAssertTrue(gate.pending)
        context.readSystemMode = { InputModes.mixed }
        controller.activateServer(client)
        controller.activateServer(client)
        drain()
        XCTAssertEqual(opened, 1)
        controller.deactivateServer(client)
        controller.activateServer(client)
        drain()
        XCTAssertEqual(opened, 1)
    }

    func testAsksForKeyDownAndModifierEvents() {
        let mask = NSEvent.EventTypeMask(rawValue: UInt64(controller.recognizedEvents(client)))
        XCTAssertTrue(mask.contains(.keyDown))
        XCTAssertTrue(mask.contains(.flagsChanged))
    }

    func testTypingThroughTheController() throws {
        controller.activateServer(client)
        XCTAssertTrue(controller.handle(try keyDown("n", keyCode: 45), client: client))
        XCTAssertEqual(client.field.markedString, "n")
        XCTAssertEqual(display.caret, NSRect(x: 300, y: 400, width: 1, height: 18))
        XCTAssertEqual(display.list?.items.count, 9)

        XCTAssertTrue(controller.handle(try keyDown(" ", keyCode: 49), client: client))
        XCTAssertEqual(client.field.string, "測試")
        XCTAssertFalse(controller.handle(try keyDown(" ", keyCode: 49), client: client))
        XCTAssertFalse(controller.handle(try keyDown("c", keyCode: 8, flags: .command), client: client))
    }

    func testCandidateActionTargetsOnlyTheActiveFieldAndKeepsComposing() throws {
        controller.activateServer(client)
        XCTAssertTrue(controller.handle(try keyDown("h", keyCode: 4), client: client))
        let row = try XCTUnwrap(display.list?.items[1])
        let change = try XCTUnwrap(AppContext.shared.panel.onPreference)
        XCTAssertTrue(change(1, .always))
        XCTAssertEqual(display.list?.items.first?.text, row.text)
        XCTAssertEqual(client.field.markedString, "h")
        controller.deactivateServer(client)
        XCTAssertFalse(change(0, .reset))
        XCTAssertEqual(client.field.string, "h")
        XCTAssertEqual(AppContext.shared.engine?.preferences()?.first?.text, row.text)
    }

    func testCommitCompositionAndLosingFocusFinish() throws {
        controller.activateServer(client)
        _ = controller.handle(try keyDown("a", keyCode: 0), client: client)
        controller.commitComposition(client)
        XCTAssertEqual(client.field.string, "a")
        XCTAssertNil(display.list)

        _ = controller.handle(try keyDown("b", keyCode: 11), client: client)
        controller.deactivateServer(client)
        XCTAssertEqual(client.field.string, "ab")
        XCTAssertNil(client.field.marked)
    }

    func testAnotherProgramSelectingAnotherInputSourceFinishesTheField() throws {
        controller.activateServer(client)
        _ = controller.handle(try keyDown("a", keyCode: 0), client: client)
        XCTAssertNotNil(display.list)

        // TISSelectInputSource by another program: no deactivateServer.
        controller.otherInputSourceSelected()
        XCTAssertEqual(client.field.string, "a")
        XCTAssertNil(client.field.marked)
        XCTAssertNil(display.list)

        // When the system deactivates the field as well, nothing more happens.
        controller.deactivateServer(client)
        XCTAssertEqual(client.field.string, "a")
        controller.otherInputSourceSelected()
        XCTAssertEqual(client.field.string, "a")
    }

    func testTheSystemsEnglishEntryIsOnlyTheIconOfTheEnginesState() throws {
        controller.activateServer(client)
        controller.setValue(
            InputModes.english as NSString, forTag: kTextServiceInputModePropertyTag, client: client)
        _ = controller.handle(try keyDown("a", keyCode: 0), client: client)
        XCTAssertEqual(display.list?.items.count, 9, "the engine is still in Chinese typing")
    }

    func testMenuSaysWhenTheStandInIsUsed() throws {
        let items = try XCTUnwrap(controller.menu()).items.filter { !$0.isSeparatorItem }
        // Modes, punctuation, conversion, the stand-in line, version, restart and settings.
        XCTAssertEqual(items.count, 8)
        XCTAssertEqual(items[3].action, #selector(HohoInputController.toggleChinese(_:)))
        XCTAssertEqual(items[3].keyEquivalent, "f")
        XCTAssertEqual(items[3].keyEquivalentModifierMask, [.control, .shift])
        XCTAssertFalse(items[4].isEnabled)
        XCTAssertFalse(items[4].title.isEmpty)
        XCTAssertFalse(items[5].isEnabled)
        XCTAssertTrue(items[5].title.hasPrefix("版本 "), items[5].title)
        XCTAssertEqual(items[6].action, #selector(HohoInputController.restart(_:)))
        XCTAssertNil(items.first { $0.action == #selector(HohoInputController.redeploy(_:)) })
    }

    /// The lines for modes and punctuation (not the settings window's, the
    /// restart's or the redeploy's).
    private func menuLines() throws -> [NSMenuItem] {
        let others = [
            #selector(HohoInputController.toggleChinese(_:)),
            #selector(HohoInputController.openSettings(_:)),
            #selector(HohoInputController.restart(_:)),
            #selector(HohoInputController.redeploy(_:)),
        ]
        return try XCTUnwrap(controller.menu()).items.filter {
            !$0.isSeparatorItem && $0.action != nil && !others.contains($0.action!)
        }
    }

    func testMenuHasTheModesAndPunctuation() throws {
        controller.activateServer(client)
        let lines = try menuLines()
        // Outside the bundle the strings fall back to the Chinese ones.
        XCTAssertEqual(lines.map(\.title), ["中文", "英文", "全形標點"])
        XCTAssertEqual(lines.map(\.state), [.on, .off, .off])
    }

    /// What InputMethodKit sends a menu line's action: the client among the values.
    private var menuInfo: NSDictionary { ["IMKCommandClient": client!] }

    func testPickingMenuLines() throws {
        let status = FakeStatus()
        AppContext.shared.status = status
        controller.activateServer(client)

        controller.perform(try menuLines()[2].action, with: menuInfo)
        XCTAssertEqual(try menuLines().map(\.state), [.on, .off, .on])
        XCTAssertEqual(status.labels.last, "中 全")

        controller.perform(try menuLines()[2].action, with: menuInfo)
        XCTAssertEqual(try menuLines().map(\.state), [.on, .off, .off])
        XCTAssertEqual(status.labels.last, "中 半")

        controller.perform(try menuLines()[1].action, with: menuInfo)
        XCTAssertEqual(try menuLines().map(\.state), [.off, .on, .off])
        XCTAssertEqual(client.field.selectedModes.last, InputModes.english)
        if #available(macOS 14, *) {
            XCTAssertEqual(status.labels, ["中 全", "中 半"])
            XCTAssertGreaterThan(status.hideCount, 0)
        } else {
            XCTAssertEqual(status.labels.last, "英 半")
        }

        controller.perform(try menuLines()[0].action, with: menuInfo)
        XCTAssertEqual(try menuLines().map(\.state), [.on, .off, .off])
        controller.perform(try menuLines()[1].action, with: menuInfo)
        let punctuation = try XCTUnwrap(controller.menu()).items.first { $0.title == "全形標點" }
        XCTAssertEqual(punctuation?.isEnabled, false, "English is always half width")
        XCTAssertFalse(controller.handle(try keyDown("a", keyCode: 0), client: client))
    }

    func testScriptShortcutAndMenuActOnTheSameIMKSelection() throws {
        controller.activateServer(client)
        client.field.insertText("早晨，頭髮🙂", replacementRange: notFoundRange)
        client.field.selection = NSRange(location: 3, length: 2)
        let key = try keyDown("F", keyCode: 3, flags: [.shift, .control])
        XCTAssertTrue(controller.handle(key, client: client))
        XCTAssertEqual(client.field.string, "早晨，头发🙂")
        controller.perform(#selector(HohoInputController.toggleChinese(_:)), with: menuInfo)
        XCTAssertEqual(client.field.string, "早晨，頭髮🙂")
        controller.deactivateServer(client)
        controller.perform(#selector(HohoInputController.toggleChinese(_:)), with: menuInfo)
        XCTAssertEqual(client.field.string, "早晨，頭髮🙂")
    }

    func testControlDotGoesToTheEngine() throws {
        controller.activateServer(client)
        XCTAssertTrue(controller.handle(try keyDown(".", keyCode: 47, flags: .control), client: client))
        XCTAssertEqual(try menuLines()[2].state, .on)
        XCTAssertFalse(controller.handle(try keyDown(".", keyCode: 47, flags: .command), client: client))
        XCTAssertFalse(controller.handle(try keyDown("a", keyCode: 0, flags: .control), client: client))
    }

    func testWithoutEngineKeysPassAndTheMenuSaysWhy() throws {
        AppContext.shared.engine = nil
        AppContext.shared.engineError = "dictionary folder not found"
        controller = try XCTUnwrap(HohoInputController(server: nil, delegate: nil, client: nil))
        XCTAssertFalse(controller.handle(try keyDown("a", keyCode: 0), client: client))
        XCTAssertFalse(controller.handle(try keyDown(" ", keyCode: 49), client: client))
        XCTAssertEqual(client.field.calls, [])

        let items = try XCTUnwrap(controller.menu()).items
        // Why, what it means, then the settings window.
        XCTAssertEqual(items.count, 4)
        XCTAssertTrue(items[0].title.contains("dictionary folder not found"))
        XCTAssertFalse(items[0].isEnabled)
        XCTAssertEqual(items[3].action, #selector(HohoInputController.openSettings(_:)))
    }

    func testEngineThatOpensLaterIsPickedUp() throws {
        AppContext.shared.engine = nil
        controller = try XCTUnwrap(HohoInputController(server: nil, delegate: nil, client: nil))
        XCTAssertFalse(controller.handle(try keyDown("a", keyCode: 0), client: client))
        AppContext.shared.engine = try makeStubEngine()
        XCTAssertTrue(controller.handle(try keyDown("a", keyCode: 0), client: client))
    }
}
