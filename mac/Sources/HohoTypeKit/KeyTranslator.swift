import AppKit
import CHoho

/// What the shell needs from an NSEvent. Kept apart from NSEvent so the rest
/// can be driven by tests.
public struct RawKeyEvent: Equatable {
    public enum Kind: Equatable {
        case keyDown
        case flagsChanged
    }

    public var kind: Kind
    public var keyCode: UInt16
    public var characters: String?
    public var charactersIgnoringModifiers: String?
    /// NSEvent.modifierFlags.rawValue, including the device-dependent bits that
    /// tell the left key from the right one.
    public var modifierFlags: UInt
    public var isRepeat = false
    /// Time of the keystroke, in the engine's Unix milliseconds. Synthesized
    /// events without a timestamp use the session's clock instead.
    private(set) var timeMs: UInt64?

    public init(
        kind: Kind, keyCode: UInt16, characters: String? = nil,
        charactersIgnoringModifiers: String? = nil, modifierFlags: UInt = 0
    ) {
        self.kind = kind
        self.keyCode = keyCode
        self.characters = characters
        self.charactersIgnoringModifiers = charactersIgnoringModifiers
        self.modifierFlags = modifierFlags
    }

    public init?(_ event: NSEvent) {
        switch event.type {
        case .keyDown:
            // `characters` raises for flagsChanged events, so it is only read here.
            self.init(
                kind: .keyDown, keyCode: event.keyCode, characters: event.characters,
                charactersIgnoringModifiers: event.charactersIgnoringModifiers,
                modifierFlags: event.modifierFlags.rawValue
            )
            isRepeat = event.isARepeat
        case .flagsChanged:
            self.init(
                kind: .flagsChanged, keyCode: event.keyCode,
                modifierFlags: event.modifierFlags.rawValue
            )
        default:
            return nil
        }
        // A client can deliver a whole batch of keys long after they were
        // typed. Measuring the interval on receipt would change a Shift tap
        // into a long press, or a long press into a tap.
        let uptime = ProcessInfo.processInfo.systemUptime
        if event.timestamp > 0, event.timestamp <= uptime {
            let age = uptime - event.timestamp
            timeMs = UInt64(max(0, Date().timeIntervalSince1970 - age) * 1000)
        }
    }
}

/// Turns key events into what the engine takes. It decides nothing about typing.
public struct KeyTranslator {
    /// Modifier keys currently held, by key code. Some events lack either
    /// the key code or the left/right bits.
    private var heldModifiers: Set<UInt16> = []
    private var previousModifiers: NSEvent.ModifierFlags = []

    private var lastShiftEdge: (code: UInt16, flags: UInt, time: UInt64)?

    public init() {}

    public mutating func translate(_ event: RawKeyEvent) -> KeyInput? {
        translate(event, at: event.timeMs)
    }

    mutating func translate(_ event: RawKeyEvent, at time: UInt64?) -> KeyInput? {
        if isDuplicateShift(event, at: time) { return nil }
        defer {
            previousModifiers = NSEvent.ModifierFlags(rawValue: event.modifierFlags)
                .intersection(Self.trackedModifiers)
            // The release may lack the code we saw on the press. Once no
            // modifiers remain, a stale key must not block later Shift taps.
            if previousModifiers.isEmpty { heldModifiers.removeAll(keepingCapacity: true) }
        }
        switch event.kind {
        case .keyDown: return translateKeyDown(event)
        case .flagsChanged: return translateFlagsChanged(event)
        }
    }

    // MARK: Key codes

    enum KeyCode {
        static let leftShift: UInt16 = 56
        static let rightShift: UInt16 = 60
        static let capsLock: UInt16 = 57
        static let leftControl: UInt16 = 59
        static let rightControl: UInt16 = 62
        static let leftOption: UInt16 = 58
        static let rightOption: UInt16 = 61
        static let leftCommand: UInt16 = 55
        static let rightCommand: UInt16 = 54
        static let function: UInt16 = 63
        static let backspace: UInt16 = 51
        static let tab: UInt16 = 48
    }

    private static let specialKeys: [UInt16: Int] = [
        49: HOHO_KEY_SPACE,
        36: HOHO_KEY_RETURN,
        76: HOHO_KEY_RETURN, // Enter on the number pad
        51: HOHO_KEY_BACKSPACE,
        53: HOHO_KEY_ESCAPE,
        48: HOHO_KEY_TAB,
        126: HOHO_KEY_UP,
        125: HOHO_KEY_DOWN,
        123: HOHO_KEY_LEFT,
        124: HOHO_KEY_RIGHT,
        116: HOHO_KEY_PAGE_UP,
        121: HOHO_KEY_PAGE_DOWN,
        117: HOHO_KEY_DELETE,
        115: HOHO_KEY_HOME,
        119: HOHO_KEY_END,
    ]

    /// (generic flag, device-dependent bit of this key) per modifier key code.
    private static let modifierKeys: [UInt16: (flag: NSEvent.ModifierFlags, deviceBit: UInt)] = [
        KeyCode.leftShift: (.shift, 0x0002),
        KeyCode.rightShift: (.shift, 0x0004),
        KeyCode.leftControl: (.control, 0x0001),
        KeyCode.rightControl: (.control, 0x2000),
        KeyCode.leftOption: (.option, 0x0020),
        KeyCode.rightOption: (.option, 0x0040),
        KeyCode.leftCommand: (.command, 0x0008),
        KeyCode.rightCommand: (.command, 0x0010),
    ]
    private static let allDeviceBits: UInt = 0x207F
    private static let trackedModifiers: NSEvent.ModifierFlags = [
        .shift, .control, .option, .command, .function, .capsLock,
    ]

    // MARK: Translation

    private func flags(_ event: RawKeyEvent) -> UInt32 {
        let modifiers = NSEvent.ModifierFlags(rawValue: event.modifierFlags)
        var flags = 0
        if modifiers.contains(.shift) { flags |= HOHO_FLAG_SHIFT }
        if modifiers.contains(.control) { flags |= HOHO_FLAG_CONTROL }
        if modifiers.contains(.option) { flags |= HOHO_FLAG_OPTION }
        if modifiers.contains(.command) { flags |= HOHO_FLAG_COMMAND }
        if modifiers.contains(.capsLock) { flags |= HOHO_FLAG_CAPS_LOCK }
        return UInt32(flags)
    }

    private func translateKeyDown(_ event: RawKeyEvent) -> KeyInput {
        let flags = flags(event)
        if let key = Self.specialKeys[event.keyCode] {
            return KeyInput(key: UInt32(key), flags: flags)
        }
        // With Control, Option or Command held, `characters` is a control code or
        // an Option-layer symbol; the engine gets the key's own character (with
        // Shift applied) and reads the rest from the flags.
        let chorded = flags & UInt32(HOHO_FLAG_CONTROL | HOHO_FLAG_OPTION | HOHO_FLAG_COMMAND) != 0
        // Some IMK clients report the space character but omit key code 49.
        // Leave Command, Control and Option shortcuts on their original path.
        if event.keyCode == 0, !chorded, event.characters == " " {
            return KeyInput(key: UInt32(HOHO_KEY_SPACE), flags: flags)
        }
        // A client can omit the hardware code for Return or keypad Enter.
        // Preserve shortcuts, and let the engine decide whether to consume it.
        if event.keyCode == 0, flags == 0, event.modifierFlags & NSEvent.ModifierFlags.function.rawValue == 0,
           let text = event.characters, text == "\r" || text == "\n" || text == "\u{3}" {
            return KeyInput(key: UInt32(HOHO_KEY_RETURN))
        }
        var typed = chorded ? event.charactersIgnoringModifiers : event.characters
        // Some clients only report the Control-F scalar for the chord.
        if typed == nil, flags & UInt32(HOHO_FLAG_CONTROL | HOHO_FLAG_SHIFT) == UInt32(HOHO_FLAG_CONTROL | HOHO_FLAG_SHIFT),
           flags & UInt32(HOHO_FLAG_OPTION | HOHO_FLAG_COMMAND) == 0,
           let value = event.characters, ["F", "f", "\u{6}"].contains(value) {
            typed = "F"
        }
        // A client may omit characters but preserve the keyboard layout's
        // unmodified digit or semicolon. Never guess from physical key codes,
        // consume a dead key (an empty string) or reinterpret a shifted symbol.
        if typed == nil, !chorded, flags & UInt32(HOHO_FLAG_SHIFT) == 0,
           let plain = event.charactersIgnoringModifiers, plain.utf8.count == 1,
           let byte = plain.utf8.first, byte == 59 || (48...57).contains(byte) {
            typed = plain
        }
        guard let scalars = typed?.unicodeScalars, scalars.count == 1, let scalar = scalars.first,
              Self.isPrinting(scalar)
        else {
            // A key the engine has no name for (function keys, 英数 and かな, dead
            // keys). It does not use it, but must see it to know that a Shift
            // held meanwhile was not pressed alone.
            return KeyInput(key: UInt32(HOHO_KEY_OTHER), flags: flags)
        }
        return KeyInput(key: UInt32(HOHO_KEY_CHARACTER), character: scalar.value, flags: flags)
    }

    private static func isPrinting(_ scalar: Unicode.Scalar) -> Bool {
        let value = scalar.value
        if value < 0x20 || value == 0x7F { return false }
        // Function keys, arrows and the like come as private-use characters.
        if (0xF700...0xF8FF).contains(value) { return false }
        return true
    }

    /// A second copy can omit the key code or change the non-coalesced
    /// flag. Ignore only a matching, closely timed edge. Another key,
    /// a chord or a later repeat must still reach the engine.
    private mutating func isDuplicateShift(_ event: RawKeyEvent, at time: UInt64?) -> Bool {
        guard event.kind == .flagsChanged, let time,
              event.keyCode == 0 || event.keyCode == KeyCode.leftShift || event.keyCode == KeyCode.rightShift
        else {
            lastShiftEdge = nil
            return false
        }
        let flags = event.modifierFlags & (Self.trackedModifiers.rawValue | Self.allDeviceBits)
        var code = event.keyCode
        if code == 0 {
            switch flags & Self.allDeviceBits {
            case 0x0002: code = KeyCode.leftShift
            case 0x0004: code = KeyCode.rightShift
            default: break
            }
        }
        if let last = lastShiftEdge, code == last.code, flags == last.flags,
           time >= last.time, time - last.time <= 15 {
            return true
        }
        lastShiftEdge = (code, flags, time)
        return false
    }

    /// Some IMK clients strip the key code and even the side bit. Use 0
    /// for an isolated, unsided Shift. Never guess left or right.
    private func unnamedShift(_ modifiers: NSEvent.ModifierFlags) -> UInt16? {
        let current = modifiers.intersection(Self.trackedModifiers)
        if current.isEmpty {
            guard previousModifiers == .shift, heldModifiers.count == 1, let key = heldModifiers.first,
                  key == KeyCode.leftShift || key == KeyCode.rightShift || key == 0 else { return nil }
            return key
        }
        guard current == .shift, previousModifiers.isEmpty else { return nil }
        switch modifiers.rawValue & Self.allDeviceBits {
        case 0: return 0
        case 0x0002: return KeyCode.leftShift
        case 0x0004: return KeyCode.rightShift
        default: return nil
        }
    }

    /// A flagsChanged notification need not be a new press. Only one
    /// side may change, and the aggregate flag must agree with both sides.
    /// With no side bits, a repeated generic Shift flag is ambiguous.
    private func shiftTransition(
        code: UInt16, deviceBit: UInt, modifiers: NSEvent.ModifierFlags
    ) -> Bool? {
        // Fn has no engine flag of its own. A Shift chord with it must
        // reach the engine as a cancelling modifier, never as a lone tap.
        guard !modifiers.contains(.function), !previousModifiers.contains(.function) else { return nil }
        // Some apps only identify which Shift was pressed on its release.
        if previousModifiers == .shift, heldModifiers == [0],
           modifiers.intersection(Self.trackedModifiers).isEmpty,
           modifiers.rawValue & Self.allDeviceBits == 0 {
            return false
        }
        let otherCode = code == KeyCode.leftShift ? KeyCode.rightShift : KeyCode.leftShift
        let otherHeld = heldModifiers.contains(otherCode)
        let wasHeld = heldModifiers.contains(code)
        let sides = modifiers.rawValue & 0x0006
        let pressed = sides == 0 ? modifiers.contains(.shift) : sides & deviceBit != 0
        guard pressed != wasHeld, otherHeld == (sides & ~deviceBit != 0),
              previousModifiers.contains(.shift) == (wasHeld || otherHeld),
              modifiers.contains(.shift) == (pressed || otherHeld) else { return nil }
        return pressed
    }

    private mutating func translateFlagsChanged(_ event: RawKeyEvent) -> KeyInput? {
        let modifiers = NSEvent.ModifierFlags(rawValue: event.modifierFlags)
        // An unrecognised modifier while Shift is down also cancels a tap.
        let cancelShift = previousModifiers.contains(.shift) || modifiers.contains(.shift)
            ? KeyInput(key: UInt32(HOHO_KEY_OTHER_MODIFIER), flags: flags(event)) : nil
        guard let code = event.keyCode == 0 ? unnamedShift(modifiers) : event.keyCode else {
            return cancelShift
        }
        let key: Int
        let pressed: Bool

        switch code {
        case 0:
            key = HOHO_KEY_UNSPECIFIED_SHIFT
            pressed = modifiers.contains(.shift)
        case KeyCode.capsLock:
            // The system reports Caps Lock as its state turning on or off, not as
            // the key going down and up.
            key = HOHO_KEY_CAPS_LOCK
            pressed = modifiers.contains(.capsLock)
        case KeyCode.function:
            key = HOHO_KEY_OTHER_MODIFIER
            pressed = modifiers.contains(.function)
        default:
            guard let (flag, deviceBit) = Self.modifierKeys[code] else { return cancelShift }
            if flag == .shift {
                guard let transition = shiftTransition(code: code, deviceBit: deviceBit, modifiers: modifiers)
                else { return cancelShift }
                key = code == KeyCode.leftShift ? HOHO_KEY_LEFT_SHIFT : HOHO_KEY_RIGHT_SHIFT
                pressed = transition
            } else {
                key = HOHO_KEY_OTHER_MODIFIER
                if !modifiers.contains(flag) {
                    pressed = false
                } else if event.modifierFlags & Self.allDeviceBits != 0 {
                    pressed = event.modifierFlags & deviceBit != 0
                } else {
                    pressed = !heldModifiers.contains(code)
                }
            }
        }

        if pressed {
            heldModifiers.insert(code)
        } else {
            heldModifiers.remove(code)
        }
        var flags = flags(event)
        if !pressed { flags |= UInt32(HOHO_FLAG_RELEASE) }
        return KeyInput(key: UInt32(key), flags: flags)
    }
}
