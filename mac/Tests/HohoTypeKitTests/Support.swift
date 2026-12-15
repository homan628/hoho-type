import AppKit
import XCTest

@testable import HohoTypeKit

/// A text field in memory, behaving like a standard Cocoa text view.
final class FakeTextClient: TextClient {
    var showsInputSourceIndicator = false
    var text = NSMutableString()
    var selection = NSRange(location: 0, length: 0)
    var marked: NSRange?
    var lastMarkedAttributes: NSAttributedString?

    /// False for apps that do not tell where the caret is (terminals).
    var reportsCaret = true
    /// When set, `selectedRange` answers this instead of the real caret, like
    /// an app that updates its caret late.
    var staleSelection: NSRange?
    var caret: NSRect? = NSRect(x: 100, y: 500, width: 2, height: 18)
    /// When set, the app removes marked text after the call that clears it, as
    /// Chrome and Electron apps do: until `catchUp()` the caret, the marked
    /// range and the text read as they were before.
    var removesMarkedTextLate = false
    private var before: (text: String, selection: NSRange, marked: NSRange?)?
    /// Calls with a replacement range made while the app still had marked text.
    var rangesWhileMarked = 0

    var calls: [String] = []
    var selectedModes: [String] = []
    /// Lets a test play the system answering a mode request.
    var onSelectMode: ((String) -> Void)?

    init(_ initial: String = "") {
        text = NSMutableString(string: initial)
        selection = NSRange(location: text.length, length: 0)
    }

    var string: String { text as String }
    var markedString: String? { marked.map { text.substring(with: $0) } }

    func selectedRange() -> NSRange {
        guard reportsCaret else { return notFoundRange }
        return staleSelection ?? before?.selection ?? selection
    }

    func markedRange() -> NSRange {
        guard reportsCaret else { return notFoundRange }
        return (before == nil ? marked : before?.marked) ?? NSRange(location: NSNotFound, length: 0)
    }

    func string(in range: NSRange) -> String? {
        let text = before.map { NSString(string: $0.text) } ?? (self.text as NSString)
        guard reportsCaret, range.location >= 0, NSMaxRange(range) <= text.length else { return nil }
        return text.substring(with: range)
    }

    /// The app has removed the marked text it was told to (`removesMarkedTextLate`).
    func catchUp() {
        before = nil
    }

    private func noteRange(_ replacementRange: NSRange) {
        if replacementRange.location != NSNotFound, marked != nil || before?.marked != nil {
            rangesWhileMarked += 1
        }
    }

    func insertText(_ string: String, replacementRange: NSRange) {
        calls.append("insert")
        noteRange(replacementRange)
        let target: NSRange
        if replacementRange.location != NSNotFound {
            target = replacementRange
        } else {
            target = marked ?? selection
        }
        text.replaceCharacters(in: target, with: string)
        marked = nil
        selection = NSRange(location: target.location + (string as NSString).length, length: 0)
    }

    func setMarkedText(_ string: NSAttributedString, selectionRange: NSRange, replacementRange: NSRange) {
        calls.append("mark")
        noteRange(replacementRange)
        if removesMarkedTextLate, string.length == 0, marked != nil, before == nil {
            before = (self.string, selection, marked)
        }
        let target: NSRange
        if replacementRange.location != NSNotFound {
            target = replacementRange
        } else {
            target = marked ?? selection
        }
        text.replaceCharacters(in: target, with: string.string)
        marked = string.length > 0 ? NSRange(location: target.location, length: string.length) : nil
        selection = NSRange(location: target.location + selectionRange.location, length: 0)
        lastMarkedAttributes = string
    }

    /// The marked-text indexes the shell asked the caret rectangle of.
    var caretIndexes: [Int] = []

    func caretRect(markedIndex index: Int) -> NSRect? {
        caretIndexes.append(index)
        return caret
    }

    func selectInputMode(_ identifier: String) {
        selectedModes.append(identifier)
        onSelectMode?(identifier)
    }

    /// What the app does with a Backspace key it receives.
    func deleteBackward() {
        guard selection.location > 0 else { return }
        let range = text.rangeOfComposedCharacterSequence(at: selection.location - 1)
        text.deleteCharacters(in: range)
        selection = NSRange(location: range.location, length: 0)
    }
}

final class FakeDisplay: CandidateDisplay {
    var list: CandidateList?
    var caret: NSRect?
    var showCount = 0

    func show(_ list: CandidateList, near caret: NSRect?) {
        self.list = list
        self.caret = caret
        showCount += 1
    }

    func hide() {
        list = nil
    }
}

final class FakeStatus: StatusDisplay {
    var shown: [(state: TypingState, caret: NSRect?)] = []
    var hideCount = 0

    var labels: [String] { shown.map(\.state.label) }

    func show(_ state: TypingState, near caret: NSRect?) {
        shown.append((state, caret))
    }

    func hide() {
        hideCount += 1
    }
}

final class FakeKeyPoster: KeyPoster {
    var canPost = true
    var posted = 0

    func postBackspaces(_ count: Int) {
        posted += count
    }
}

/// Delayed work that runs when the test says so.
final class ManualScheduler {
    private var items: [(id: Int, work: () -> Void)] = []
    private var nextID = 0

    var pendingCount: Int { items.count }

    func schedule(_ delay: TimeInterval, _ work: @escaping () -> Void) -> () -> Void {
        let id = nextID
        nextID += 1
        items.append((id, work))
        return { [weak self] in self?.items.removeAll { $0.id == id } }
    }

    func runNext() {
        guard !items.isEmpty else { return }
        items.removeFirst().work()
    }

    func runAll() {
        while !items.isEmpty {
            items.removeFirst().work()
        }
    }
}

enum Keys {
    static let space: UInt16 = 49
    static let `return`: UInt16 = 36
    static let backspace: UInt16 = 51
    static let escape: UInt16 = 53
    static let down: UInt16 = 125
    static let leftShift: UInt16 = 56
    static let rightShift: UInt16 = 60
    static let capsLock: UInt16 = 57

    static let shiftFlag = NSEvent.ModifierFlags.shift.rawValue
    static let commandFlag = NSEvent.ModifierFlags.command.rawValue
    static let controlFlag = NSEvent.ModifierFlags.control.rawValue
    static let capsFlag = NSEvent.ModifierFlags.capsLock.rawValue
    static let leftShiftBit: UInt = 0x2
    static let rightShiftBit: UInt = 0x4

    static func character(_ character: String, flags: UInt = 0) -> RawKeyEvent {
        RawKeyEvent(
            kind: .keyDown, keyCode: 0, characters: character,
            charactersIgnoringModifiers: character, modifierFlags: flags)
    }

    static func special(_ keyCode: UInt16, flags: UInt = 0) -> RawKeyEvent {
        RawKeyEvent(kind: .keyDown, keyCode: keyCode, modifierFlags: flags)
    }

    static func flagsChanged(_ keyCode: UInt16, flags: UInt) -> RawKeyEvent {
        RawKeyEvent(kind: .flagsChanged, keyCode: keyCode, modifierFlags: flags)
    }
}

/// A stub engine over temporary folders. Unless `asShipped`, Shift pressed
/// alone switches and Backspace right after a commit takes it back (settings
/// that are off as shipped), so the shell's paths for them stay covered.
func makeStubEngine(asShipped: Bool = false) throws -> Engine {
    let base = FileManager.default.temporaryDirectory
        .appendingPathComponent("hoho-tests-\(UUID().uuidString)", isDirectory: true)
    let dictionary = base.appendingPathComponent("dict", isDirectory: true)
    try FileManager.default.createDirectory(at: dictionary, withIntermediateDirectories: true)
    let engine = try Engine(
        dictionaryFolder: dictionary.path, userFolder: base.appendingPathComponent("user").path)
    if !asShipped {
        engine.setSettings([
            "backspace_takes_back": true, "left_shift": "english", "right_shift": "next",
        ])
    }
    return engine
}
