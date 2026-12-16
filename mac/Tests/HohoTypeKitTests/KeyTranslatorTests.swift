import AppKit
import CHoho
import XCTest

@testable import HohoTypeKit

final class KeyTranslatorTests: XCTestCase {
    private func keyDown(
        _ characters: String, ignoring: String? = nil, keyCode: UInt16,
        flags: NSEvent.ModifierFlags = []
    ) throws -> RawKeyEvent {
        let event = try XCTUnwrap(NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0,
            context: nil, characters: characters, charactersIgnoringModifiers: ignoring ?? characters,
            isARepeat: false, keyCode: keyCode))
        return try XCTUnwrap(RawKeyEvent(event))
    }

    private func flagsChanged(keyCode: UInt16, flags: UInt) throws -> RawKeyEvent {
        let event = try XCTUnwrap(NSEvent.keyEvent(
            with: .flagsChanged, location: .zero,
            modifierFlags: NSEvent.ModifierFlags(rawValue: flags), timestamp: 0, windowNumber: 0,
            context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false,
            keyCode: keyCode))
        return try XCTUnwrap(RawKeyEvent(event))
    }

    private func translate(_ event: RawKeyEvent) -> KeyInput? {
        var translator = KeyTranslator()
        return translator.translate(event)
    }

    func testLetter() throws {
        let input = translate(try keyDown("a", keyCode: 0))
        XCTAssertEqual(input, KeyInput(key: UInt32(HOHO_KEY_CHARACTER), character: 97, flags: 0))
    }

    func testShiftIsAppliedToTheCharacter() throws {
        let capital = translate(try keyDown("A", keyCode: 0, flags: .shift))
        XCTAssertEqual(capital?.character, 65)
        XCTAssertEqual(capital?.flags, UInt32(HOHO_FLAG_SHIFT))

        let symbol = translate(try keyDown("!", keyCode: 18, flags: .shift))
        XCTAssertEqual(symbol?.character, 33)
        XCTAssertEqual(symbol?.key, UInt32(HOHO_KEY_CHARACTER))
    }

    func testCapsLockSetsItsFlagAndKeepsTheTypedCharacter() throws {
        let input = translate(try keyDown("A", ignoring: "a", keyCode: 0, flags: .capsLock))
        XCTAssertEqual(input?.character, 65)
        XCTAssertEqual(input?.flags, UInt32(HOHO_FLAG_CAPS_LOCK))
    }

    func testShiftSpaceKeepsTheModifierForHomophoneLookup() throws {
        let input = translate(try keyDown(" ", keyCode: 49, flags: .shift))
        XCTAssertEqual(input, KeyInput(key: UInt32(HOHO_KEY_SPACE), flags: UInt32(HOHO_FLAG_SHIFT)))
    }

    func testShiftSpaceWithMissingKeyCode() throws {
        var translator = KeyTranslator()
        let flags = Keys.shiftFlag | Keys.leftShiftBit
        _ = translator.translate(try flagsChanged(keyCode: 56, flags: flags))
        let space = try keyDown(" ", keyCode: 0, flags: .init(rawValue: flags))
        XCTAssertEqual(translator.translate(space), KeyInput(key: UInt32(HOHO_KEY_SPACE), flags: UInt32(HOHO_FLAG_SHIFT)))
        let release = translator.translate(try flagsChanged(keyCode: 56, flags: 0))
        XCTAssertEqual(release, KeyInput(key: UInt32(HOHO_KEY_LEFT_SHIFT), flags: UInt32(HOHO_FLAG_RELEASE)))
    }

    func testSpaceWithMissingKeyCodeDoesNotTakeOverShortcuts() throws {
        for shortcut: NSEvent.ModifierFlags in [.control, .command, .option] {
            let event = try keyDown(" ", keyCode: 0, flags: [.shift, shortcut])
            XCTAssertEqual(translate(event)?.key, UInt32(HOHO_KEY_CHARACTER))
        }
    }

    func testReturnWithMissingKeyCode() throws {
        for character in ["\r", "\n", "\u{3}"] {
            let event = try keyDown(character, keyCode: 0)
            XCTAssertEqual(translate(event), KeyInput(key: UInt32(HOHO_KEY_RETURN)))
            for modifier: NSEvent.ModifierFlags in [.shift, .control, .option, .command, .function] {
                let shortcut = try keyDown(character, keyCode: 0, flags: modifier)
                XCTAssertEqual(translate(shortcut)?.key, UInt32(HOHO_KEY_OTHER))
            }
        }
    }

    func testSpecialKeysGoByKeyCode() throws {
        let cases: [(UInt16, Int)] = [
            (49, HOHO_KEY_SPACE), (36, HOHO_KEY_RETURN), (76, HOHO_KEY_RETURN),
            (51, HOHO_KEY_BACKSPACE), (53, HOHO_KEY_ESCAPE), (48, HOHO_KEY_TAB),
            (126, HOHO_KEY_UP), (125, HOHO_KEY_DOWN), (123, HOHO_KEY_LEFT), (124, HOHO_KEY_RIGHT),
            (116, HOHO_KEY_PAGE_UP), (121, HOHO_KEY_PAGE_DOWN), (117, HOHO_KEY_DELETE),
            (115, HOHO_KEY_HOME), (119, HOHO_KEY_END),
        ]
        for (keyCode, expected) in cases {
            let input = translate(try keyDown("\u{F700}", keyCode: keyCode))
            XCTAssertEqual(input?.key, UInt32(expected), "key code \(keyCode)")
            XCTAssertEqual(input?.character, 0)
        }
    }

    func testControlKeepsTheKeysOwnCharacter() throws {
        // Control+. arrives with a control code in `characters`.
        let input = translate(try keyDown("\u{0E}", ignoring: ".", keyCode: 47, flags: .control))
        XCTAssertEqual(input?.character, 46)
        XCTAssertEqual(input?.flags, UInt32(HOHO_FLAG_CONTROL))
    }

    func testOptionKeepsTheKeysOwnCharacter() throws {
        let input = translate(try keyDown("å", ignoring: "a", keyCode: 0, flags: .option))
        XCTAssertEqual(input?.character, 97)
        XCTAssertEqual(input?.flags, UInt32(HOHO_FLAG_OPTION))
    }

    func testCommandIsFlagged() throws {
        let input = translate(try keyDown("c", keyCode: 8, flags: .command))
        XCTAssertEqual(input?.character, 99)
        XCTAssertEqual(input?.hasCommand, true)
    }

    func testMissingCharactersForSnippetAndPostalKeys() {
        for (code, text) in [(UInt16(41), ";"), (UInt16(18), "1"), (UInt16(82), "0")] {
            let event = RawKeyEvent(kind: .keyDown, keyCode: code,
                                    characters: nil, charactersIgnoringModifiers: text)
            XCTAssertEqual(translate(event)?.character, text.unicodeScalars.first?.value)
            var shifted = event
            shifted.modifierFlags = NSEvent.ModifierFlags.shift.rawValue
            XCTAssertEqual(translate(shifted)?.key, UInt32(HOHO_KEY_OTHER))
        }
        let dead = RawKeyEvent(kind: .keyDown, keyCode: 41, characters: "", charactersIgnoringModifiers: ";")
        XCTAssertEqual(translate(dead)?.key, UInt32(HOHO_KEY_OTHER))
        let letter = RawKeyEvent(kind: .keyDown, keyCode: 18, characters: nil, charactersIgnoringModifiers: "e")
        XCTAssertEqual(translate(letter)?.key, UInt32(HOHO_KEY_OTHER))
    }

    func testKeysWithoutANameAreSentAsOther() throws {
        let other = KeyInput(key: UInt32(HOHO_KEY_OTHER))
        // F1, 英数 and かな of a JIS keyboard, a dead key, a key typing two characters.
        XCTAssertEqual(translate(try keyDown("\u{F704}", keyCode: 122)), other)
        XCTAssertEqual(translate(try keyDown("", keyCode: 102)), other)
        XCTAssertEqual(translate(try keyDown("", keyCode: 104)), other)
        XCTAssertEqual(translate(try keyDown("", keyCode: 10)), other)
        XCTAssertEqual(translate(try keyDown("ab", keyCode: 10)), other)
        // A control character is not a printing key either.
        XCTAssertEqual(translate(try keyDown("\u{1B}", keyCode: 71)), other)
    }

    func testOtherKeysKeepTheirFlags() throws {
        let input = translate(try keyDown("\u{F708}", keyCode: 96, flags: .shift))
        XCTAssertEqual(input, KeyInput(key: UInt32(HOHO_KEY_OTHER), flags: UInt32(HOHO_FLAG_SHIFT)))
    }

    func testLeftShiftPressAndRelease() throws {
        var translator = KeyTranslator()
        let press = translator.translate(
            try flagsChanged(keyCode: 56, flags: Keys.shiftFlag | Keys.leftShiftBit))
        XCTAssertEqual(press, KeyInput(key: UInt32(HOHO_KEY_LEFT_SHIFT), flags: UInt32(HOHO_FLAG_SHIFT)))
        let release = translator.translate(try flagsChanged(keyCode: 56, flags: 0))
        XCTAssertEqual(
            release, KeyInput(key: UInt32(HOHO_KEY_LEFT_SHIFT), flags: UInt32(HOHO_FLAG_RELEASE)))
    }

    func testRightShiftReleasedWhileLeftIsHeld() throws {
        var translator = KeyTranslator()
        _ = translator.translate(try flagsChanged(keyCode: 56, flags: Keys.shiftFlag | Keys.leftShiftBit))
        let rightDown = translator.translate(try flagsChanged(
            keyCode: 60, flags: Keys.shiftFlag | Keys.leftShiftBit | Keys.rightShiftBit))
        XCTAssertEqual(rightDown?.key, UInt32(HOHO_KEY_RIGHT_SHIFT))
        XCTAssertEqual(rightDown?.flags, UInt32(HOHO_FLAG_SHIFT))
        // Shift is still held (the left one), but the right key went up.
        let rightUp = translator.translate(
            try flagsChanged(keyCode: 60, flags: Keys.shiftFlag | Keys.leftShiftBit))
        XCTAssertEqual(rightUp?.key, UInt32(HOHO_KEY_RIGHT_SHIFT))
        XCTAssertEqual(rightUp?.flags, UInt32(HOHO_FLAG_SHIFT | HOHO_FLAG_RELEASE))
    }

    func testShiftWithoutLeftRightBitsAlternates() throws {
        var translator = KeyTranslator()
        let press = translator.translate(try flagsChanged(keyCode: 56, flags: Keys.shiftFlag))
        XCTAssertEqual(press?.flags, UInt32(HOHO_FLAG_SHIFT))
        let release = translator.translate(try flagsChanged(keyCode: 56, flags: 0))
        XCTAssertEqual(release?.flags, UInt32(HOHO_FLAG_RELEASE))
    }

    func testRepeatedShiftFlagsCancelTheTapInsteadOfRestartingIt() throws {
        for (code, bit) in [(Keys.leftShift, Keys.leftShiftBit), (Keys.rightShift, Keys.rightShiftBit)] {
            for flags in [Keys.shiftFlag | bit, Keys.shiftFlag] {
                var translator = KeyTranslator()
                let down = try flagsChanged(keyCode: code, flags: flags)
                _ = translator.translate(down)
                let duplicate = translator.translate(down)
                XCTAssertEqual(duplicate, KeyInput(key: UInt32(HOHO_KEY_OTHER_MODIFIER), flags: UInt32(HOHO_FLAG_SHIFT)))
                _ = translator.translate(try flagsChanged(keyCode: code, flags: 0))
                let next = translator.translate(down)
                XCTAssertEqual(next?.key, UInt32(code == Keys.leftShift ? HOHO_KEY_LEFT_SHIFT : HOHO_KEY_RIGHT_SHIFT))
                XCTAssertEqual(next?.flags, UInt32(HOHO_FLAG_SHIFT))
            }
        }
    }

    func testRepeatedShiftAfterTypingDoesNotArmAnotherTap() throws {
        var translator = KeyTranslator()
        let flags = Keys.shiftFlag | Keys.leftShiftBit
        let down = try flagsChanged(keyCode: Keys.leftShift, flags: flags)
        _ = translator.translate(down)
        _ = translator.translate(try keyDown("A", keyCode: 0, flags: .init(rawValue: flags)))
        XCTAssertEqual(translator.translate(down)?.key, UInt32(HOHO_KEY_OTHER_MODIFIER))
    }

    func testShiftWithFunctionOrUnknownModifierCancelsTheTap() throws {
        var translator = KeyTranslator()
        let fn = NSEvent.ModifierFlags.function.rawValue
        let flags = Keys.shiftFlag | Keys.leftShiftBit
        _ = translator.translate(try flagsChanged(keyCode: 63, flags: fn))
        let chord = translator.translate(try flagsChanged(keyCode: Keys.leftShift, flags: fn | flags))
        XCTAssertEqual(chord?.key, UInt32(HOHO_KEY_OTHER_MODIFIER))
        _ = translator.translate(try flagsChanged(keyCode: Keys.leftShift, flags: fn))
        _ = translator.translate(try flagsChanged(keyCode: 63, flags: 0))
        _ = translator.translate(try flagsChanged(keyCode: Keys.leftShift, flags: flags))
        let unknown = translator.translate(try flagsChanged(keyCode: 0x7FFF, flags: flags))
        XCTAssertEqual(unknown?.key, UInt32(HOHO_KEY_OTHER_MODIFIER))
    }

    func testCapsLockOnAndOff() throws {
        var translator = KeyTranslator()
        let on = translator.translate(try flagsChanged(keyCode: 57, flags: Keys.capsFlag))
        XCTAssertEqual(on, KeyInput(key: UInt32(HOHO_KEY_CAPS_LOCK), flags: UInt32(HOHO_FLAG_CAPS_LOCK)))
        let off = translator.translate(try flagsChanged(keyCode: 57, flags: 0))
        XCTAssertEqual(off, KeyInput(key: UInt32(HOHO_KEY_CAPS_LOCK), flags: UInt32(HOHO_FLAG_RELEASE)))
    }

    func testOtherModifiers() throws {
        var translator = KeyTranslator()
        let command = translator.translate(try flagsChanged(
            keyCode: 55, flags: NSEvent.ModifierFlags.command.rawValue | 0x8))
        XCTAssertEqual(command?.key, UInt32(HOHO_KEY_OTHER_MODIFIER))
        XCTAssertEqual(command?.flags, UInt32(HOHO_FLAG_COMMAND))
        let released = translator.translate(try flagsChanged(keyCode: 55, flags: 0))
        XCTAssertEqual(released?.flags, UInt32(HOHO_FLAG_RELEASE))
    }

    func testOtherEventTypesAreIgnored() throws {
        let event = try XCTUnwrap(NSEvent.keyEvent(
            with: .keyUp, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0,
            context: nil, characters: "a", charactersIgnoringModifiers: "a", isARepeat: false,
            keyCode: 0))
        XCTAssertNil(RawKeyEvent(event))
    }
}
