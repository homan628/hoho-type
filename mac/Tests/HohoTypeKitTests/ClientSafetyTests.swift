import AppKit
import Carbon
import InputMethodKit
import XCTest

@testable import HohoTypeKit

/// An app's text input that misbehaves in one of the ways real apps do.
final class MisbehavingIMKClient: NSObject, IMKTextInput {
    enum Behaviour {
        /// A normal text field (the FakeTextClient inside).
        case normal
        /// Every object answer is nil, every rectangle zero.
        case nils
        /// Ranges are NSNotFound or impossible.
        case notFound
        /// Every call raises an Objective-C exception.
        case raises
        /// The caret rectangle is this.
        case rect(NSRect)
        /// attributedSubstring answers an object of the wrong class.
        case wrongClass
    }

    var behaviour: Behaviour
    let field = FakeTextClient("前文")
    /// Calls that came with a nil pointer InputMethodKit would write through.
    var nilPointers: [String] = []
    var calls: [String] = []
    var notFoundRange = NSRange(location: NSNotFound, length: NSNotFound)

    init(_ behaviour: Behaviour) {
        self.behaviour = behaviour
    }

    private func raiseIfAsked(_ name: String) {
        calls.append(name)
        if case .raises = behaviour {
            NSException(name: .genericException, reason: "the app went away", userInfo: nil).raise()
        }
    }

    func insertText(_ string: Any!, replacementRange: NSRange) {
        raiseIfAsked("insertText")
        field.insertText(string as? String ?? "", replacementRange: replacementRange)
    }

    func setMarkedText(_ string: Any!, selectionRange: NSRange, replacementRange: NSRange) {
        raiseIfAsked("setMarkedText")
        let text = string as? NSAttributedString ?? NSAttributedString(string: string as? String ?? "")
        field.setMarkedText(text, selectionRange: selectionRange, replacementRange: replacementRange)
    }

    func selectedRange() -> NSRange {
        raiseIfAsked("selectedRange")
        switch behaviour {
        case .nils: return NSRange(location: NSNotFound, length: 0)
        case .notFound: return notFoundRange
        default: return field.selectedRange()
        }
    }

    func markedRange() -> NSRange {
        raiseIfAsked("markedRange")
        switch behaviour {
        case .nils: return NSRange(location: NSNotFound, length: 0)
        case .notFound: return notFoundRange
        default: return field.markedRange()
        }
    }

    func attributedSubstring(from range: NSRange) -> NSAttributedString! {
        raiseIfAsked("attributedSubstring")
        switch behaviour {
        case .nils: return nil
        case .wrongClass:
            // An NSString where an NSAttributedString was promised.
            return unsafeBitCast(NSString(string: "wrong"), to: NSAttributedString.self)
        default: return nil // so string(from:actualRange:) is asked too
        }
    }

    func string(from range: NSRange, actualRange: NSRangePointer!) -> String! {
        raiseIfAsked("stringFrom")
        if actualRange == nil { nilPointers.append("string(from:actualRange:)") }
        actualRange?.pointee = range
        if case .nils = behaviour { return nil }
        return field.string(in: range)
    }

    func length() -> Int { field.text.length }

    func characterIndex(
        for point: NSPoint, tracking mappingMode: IMKLocationToOffsetMappingMode,
        inMarkedRange: UnsafeMutablePointer<ObjCBool>!
    ) -> Int { 0 }

    func attributes(forCharacterIndex index: Int, lineHeightRectangle lineRect: UnsafeMutablePointer<NSRect>!)
        -> [AnyHashable: Any]! {
        raiseIfAsked("attributes")
        if lineRect == nil { nilPointers.append("attributes(forCharacterIndex:lineHeightRectangle:)") }
        switch behaviour {
        case .nils, .notFound: lineRect?.pointee = .zero; return nil
        case .rect(let rect): lineRect?.pointee = rect; return [:]
        default: lineRect?.pointee = NSRect(x: 300, y: 400, width: 1, height: 18); return [:]
        }
    }

    func validAttributesForMarkedText() -> [Any]! { [] }
    func overrideKeyboard(withKeyboardNamed keyboardUniqueName: String!) {}

    func selectMode(_ modeIdentifier: String!) {
        raiseIfAsked("selectMode")
        field.selectInputMode(modeIdentifier ?? "")
    }

    func supportsUnicode() -> Bool { true }

    func bundleIdentifier() -> String! {
        raiseIfAsked("bundleIdentifier")
        if case .nils = behaviour { return nil }
        return "test.misbehaving"
    }

    func windowLevel() -> CGWindowLevel { 0 }
    func supportsProperty(_ property: TSMDocumentPropertyTag) -> Bool { false }
    func uniqueClientIdentifierString() -> String! { "misbehaving" }

    func firstRect(forCharacterRange aRange: NSRange, actualRange: NSRangePointer!) -> NSRect {
        raiseIfAsked("firstRect")
        if actualRange == nil { nilPointers.append("firstRect(forCharacterRange:actualRange:)") }
        if aRange.location == NSNotFound { nilPointers.append("firstRect with NSNotFound") }
        actualRange?.pointee = aRange
        switch behaviour {
        case .rect(let rect): return rect
        case .nils: return .zero
        default: return NSRect(x: 300, y: 400, width: 1, height: 18)
        }
    }
}

/// Every call the shell makes to an app's text input, against apps that answer
/// nil, NSNotFound, garbage rectangles or raise. None may crash.
final class ClientSafetyTests: XCTestCase {
    private let someRange = NSRange(location: 0, length: 2)

    func testPointersAreNeverNil() {
        let app = MisbehavingIMKClient(.rect(.zero))
        let client = IMKTextClient(app)
        XCTAssertEqual(client.string(in: someRange), "前文")
        _ = client.caretRect(markedIndex: 3)
        XCTAssertTrue(app.calls.contains("stringFrom"))
        XCTAssertTrue(app.calls.contains("attributes"))
        XCTAssertTrue(app.calls.contains("firstRect"))
        XCTAssertEqual(app.nilPointers, [])
    }

    func testNilAnswers() {
        let app = MisbehavingIMKClient(.nils)
        let client = IMKTextClient(app)
        XCTAssertNil(client.string(in: someRange))
        XCTAssertNil(client.caretRect(markedIndex: 0))
        XCTAssertNil(client.bundleIdentifier)
        XCTAssertEqual(client.selectedRange().location, NSNotFound)
        XCTAssertNil(CaretContext.read(from: client, markedCaretOffset: nil, afterOwnCommit: false))
        XCTAssertEqual(app.nilPointers, [])
    }

    func testAnObjectOfTheWrongClassIsNotUsed() {
        let app = MisbehavingIMKClient(.wrongClass)
        // Falls back to string(from:actualRange:).
        XCTAssertEqual(IMKTextClient(app).string(in: someRange), "前文")
    }

    func testImpossibleRanges() {
        let app = MisbehavingIMKClient(.notFound)
        let client = IMKTextClient(app)
        for range in [
            NSRange(location: NSNotFound, length: NSNotFound),
            NSRange(location: NSNotFound, length: 0),
            NSRange(location: -3, length: 2),
            NSRange(location: Int.max - 1, length: 0),
        ] {
            app.notFoundRange = range
            XCTAssertEqual(client.selectedRange().location, NSNotFound, "\(range)")
            XCTAssertEqual(client.markedRange().location, NSNotFound, "\(range)")
            XCTAssertNil(client.caretRect(markedIndex: 2))
            XCTAssertNil(CaretContext.read(from: client, markedCaretOffset: 3, afterOwnCommit: false))
        }
        // A real location with an impossible length.
        app.notFoundRange = NSRange(location: 2, length: NSNotFound)
        XCTAssertEqual(client.selectedRange(), NSRange(location: 2, length: 0))
        XCTAssertEqual(app.nilPointers, [], "firstRect is never asked with NSNotFound")
        // Ranges the shell would never ask for are not sent.
        XCTAssertNil(client.string(in: NSRange(location: NSNotFound, length: 2)))
        XCTAssertNil(client.string(in: NSRange(location: 0, length: 0)))
    }

    func testEveryCallSurvivesAnException() {
        let app = MisbehavingIMKClient(.raises)
        let client = IMKTextClient(app)
        XCTAssertEqual(client.selectedRange().location, NSNotFound)
        XCTAssertEqual(client.markedRange().location, NSNotFound)
        XCTAssertNil(client.string(in: someRange))
        XCTAssertNil(client.caretRect(markedIndex: 5))
        XCTAssertNil(client.bundleIdentifier)
        client.insertText("字", replacementRange: notFoundRange)
        client.setMarkedText(
            NSAttributedString(string: "a"), selectionRange: NSRange(location: 1, length: 0),
            replacementRange: notFoundRange)
        client.selectInputMode(InputModes.english)
        // A raising call is not repeated character by character.
        XCTAssertEqual(app.calls.filter { $0 == "attributes" }.count, 1)
    }

    func testRectanglesThatSayNothing() {
        for rect in [
            NSRect.zero,
            NSRect(x: CGFloat.infinity, y: 10, width: 1, height: 18),
            NSRect(x: 10, y: CGFloat.nan, width: 1, height: 18),
            NSRect(x: 1e30, y: 10, width: 1, height: 18),
            NSRect(x: 10, y: 10, width: 1, height: -CGFloat.infinity),
        ] {
            let app = MisbehavingIMKClient(.rect(rect))
            XCTAssertNil(IMKTextClient(app).caretRect(markedIndex: 1), "\(rect)")
        }
        XCTAssertEqual(
            IMKTextClient.usableRect(NSRect(x: 100, y: 200, width: 2, height: -18)),
            NSRect(x: 100, y: 182, width: 2, height: 18))
        XCTAssertEqual(
            IMKTextClient(MisbehavingIMKClient(.rect(NSRect(x: 5, y: 6, width: 0, height: 0))))
                .caretRect(markedIndex: 0),
            NSRect(x: 5, y: 6, width: 0, height: 0), "a zero-size caret at a real place is used")
    }

    func testTypingIntoAnAppThatRaisesEverywhere() throws {
        let display = FakeDisplay()
        let status = FakeStatus()
        let session = ClientSession(
            engine: try makeStubEngine(), systemModeIdentifier: InputModes.mixed, display: display,
            status: status, keyPoster: FakeKeyPoster(), clock: { 1_700_000_000_000 },
            schedule: { _, _ in {} })
        let client = IMKTextClient(MisbehavingIMKClient(.raises))
        session.activate(client: client, systemModeIdentifier: InputModes.mixed)
        for key in [Keys.character("n"), Keys.special(Keys.space), Keys.special(Keys.backspace)] {
            _ = session.handle(key, client: client)
        }
        session.choose(index: 0, client: client)
        _ = session.handle(Keys.character(".", flags: Keys.controlFlag), client: client)
        XCTAssertNil(status.shown.last?.caret, "no caret: the badge goes to the screen corner")
        session.finish(client: client)
    }

    func testTheControllerWithAnAppThatAnswersNothing() throws {
        AppContext.shared.display = FakeDisplay()
        AppContext.shared.status = FakeStatus()
        AppContext.shared.readSystemMode = { InputModes.mixed }
        AppContext.shared.keyPoster = FakeKeyPoster()
        AppContext.shared.engine = try makeStubEngine()
        defer { AppContext.shared.engine = nil }
        for behaviour: MisbehavingIMKClient.Behaviour in [.nils, .notFound, .raises] {
            let app = MisbehavingIMKClient(behaviour)
            let controller = try XCTUnwrap(HohoInputController(server: nil, delegate: nil, client: nil))
            controller.activateServer(app)
            let event = try XCTUnwrap(NSEvent.keyEvent(
                with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0,
                context: nil, characters: "a", charactersIgnoringModifiers: "a", isARepeat: false,
                keyCode: 0))
            _ = controller.handle(event, client: app)
            controller.setValue(
                InputModes.english as NSString, forTag: kTextServiceInputModePropertyTag, client: app)
            _ = controller.menu()
            controller.commitComposition(app)
            controller.deactivateServer(app)
            XCTAssertEqual(app.nilPointers, [])
        }
    }
}
