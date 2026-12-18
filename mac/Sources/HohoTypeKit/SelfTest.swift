import AppKit
import CHoho

/// A text field in memory that behaves like a standard Cocoa text view. It
/// stands in for an app when the shell is checked without the system.
final class MemoryTextField: TextClient {
    private(set) var text = NSMutableString()
    private(set) var selection = NSRange(location: 0, length: 0)
    private(set) var marked: NSRange?
    private(set) var requestedModes: [String] = []

    var string: String { text as String }
    var markedString: String? { marked.map { text.substring(with: $0) } }

    /// The text with the part being typed in brackets.
    var rendering: String {
        guard let marked else { return "\"\(string)\"" }
        let before = text.substring(to: marked.location)
        let after = text.substring(from: NSMaxRange(marked))
        return "\"\(before)[\(text.substring(with: marked))]\(after)\""
    }

    var reportsCaret = true
    func selectedRange() -> NSRange { reportsCaret ? selection : notFoundRange }
    func markedRange() -> NSRange { reportsCaret ? (marked ?? notFoundRange) : notFoundRange }

    func string(in range: NSRange) -> String? {
        guard reportsCaret, range.location >= 0, NSMaxRange(range) <= text.length else { return nil }
        return text.substring(with: range)
    }

    private func target(_ replacementRange: NSRange) -> NSRange? {
        let range = replacementRange.location != NSNotFound ? replacementRange : (marked ?? selection)
        return NSMaxRange(range) <= text.length ? range : nil
    }

    func insertText(_ string: String, replacementRange: NSRange) {
        guard let range = target(replacementRange) else { return }
        text.replaceCharacters(in: range, with: string)
        marked = nil
        selection = NSRange(location: range.location + (string as NSString).length, length: 0)
    }

    func setMarkedText(_ string: NSAttributedString, selectionRange: NSRange, replacementRange: NSRange) {
        guard let range = target(replacementRange) else { return }
        text.replaceCharacters(in: range, with: string.string)
        marked = string.length > 0 ? NSRange(location: range.location, length: string.length) : nil
        selection = NSRange(location: range.location + min(selectionRange.location, string.length), length: 0)
    }

    func caretRect(markedIndex index: Int) -> NSRect? {
        NSRect(x: 400, y: 500, width: 1, height: 18)
    }

    /// Plays the system: it selects the entry and tells the input method so.
    var onSelectMode: ((String) -> Void)?

    func selectInputMode(_ identifier: String) {
        requestedModes.append(identifier)
        onSelectMode?(identifier)
    }

    /// What an app does with a key the input method leaves to it.
    func appReceives(_ event: RawKeyEvent) {
        guard event.kind == .keyDown else { return }
        if event.keyCode == KeyTranslator.KeyCode.backspace {
            guard selection.location > 0 else { return }
            let range = text.rangeOfComposedCharacterSequence(at: selection.location - 1)
            text.deleteCharacters(in: range)
            selection = NSRange(location: range.location, length: 0)
        } else if event.keyCode == 49 {
            insertText(" ", replacementRange: notFoundRange)
        } else if event.keyCode == KeyTranslator.KeyCode.tab {
            insertText("\t", replacementRange: notFoundRange)
        } else if event.keyCode == 0, let characters = event.characters,
                  event.modifierFlags & NSEvent.ModifierFlags.command.rawValue == 0 {
            insertText(characters, replacementRange: notFoundRange)
        }
    }
}

/// Keeps what the candidate window would show, and lays it out with the real
/// view (off screen) so that work is part of what is timed.
final class RecordingDisplay: CandidateDisplay {
    private(set) var list: CandidateList?
    private let view = CandidateView()

    func show(_ list: CandidateList, near caret: NSRect?) {
        self.list = list
        view.update(list)
    }

    func hide() {
        list = nil
    }

    func describe(limit: Int = 9) -> String {
        guard let list else { return "no menu" }
        let items = list.items.prefix(limit).enumerated().map { index, item -> String in
            let mark = index == list.highlighted ? "*" : ""
            let note = item.note.isEmpty ? "" : "(\(item.note))"
            return "\(mark)\(item.label) \(item.text)\(note)"
        }
        return "page \(list.page + 1) of \(max(list.pageCount, 1)): " + items.joined(separator: " | ")
    }

    func offers(_ text: String) -> Bool {
        list?.items.contains { $0.text == text } ?? false
    }
}

/// Keeps what the status badge would show.
final class RecordingStatus: StatusDisplay {
    private(set) var shown: [TypingState] = []

    func show(_ state: TypingState, near caret: NSRect?) {
        shown.append(state)
    }

    func hide() {}
}

private final class NoKeyPoster: KeyPoster {
    var canPost: Bool { false }
    func postBackspaces(_ count: Int) {}
}

/// One text field typed into through the whole shell.
private final class Typist {
    let field = MemoryTextField()
    let display = RecordingDisplay()
    let status = RecordingStatus()
    let session: ClientSession
    private let clock = Clock()
    /// Nanoseconds each key took in the shell.
    var timings: [UInt64] = []

    private let timers = Timers()

    /// The time passed to the engine: the real time at the start, moved on by
    /// a fixed step per key so every run is the same.
    private final class Clock {
        var now = ClientSession.wallClock()
    }

    /// Work the shell put off (waking the engine after a Shift key let go
    /// alone), run when the fixed clock passes its time.
    private final class Timers {
        var items: [(id: Int, at: UInt64, work: () -> Void)] = []
        var nextID = 0
    }

    init(engine: Engine, mode: String) {
        let clock = clock
        let timers = timers
        let schedule: Scheduler = { delay, work in
            let id = timers.nextID
            timers.nextID += 1
            timers.items.append((id, clock.now + UInt64(max(delay, 0) * 1000), work))
            return { timers.items.removeAll { $0.id == id } }
        }
        session = ClientSession(
            engine: engine, systemModeIdentifier: mode, display: display, status: status,
            keyPoster: NoKeyPoster(),
            clock: { [clock] in clock.now }, schedule: schedule)
        field.onSelectMode = { [unowned self] identifier in
            self.session.systemSelectedMode(identifier, client: self.field)
        }
        session.activate(client: field, systemModeIdentifier: mode)
    }

    /// The user stops typing for a while: put-off work that falls due runs.
    func pause(_ ms: UInt64) {
        clock.now += ms
        runDueTimers()
    }

    private func runDueTimers() {
        while let index = timers.items.firstIndex(where: { $0.at <= clock.now }) {
            timers.items.remove(at: index).work()
        }
    }

    /// Sends the key through the shell; a key it does not use goes to the "app".
    @discardableResult
    func send(_ event: RawKeyEvent, gapMs: UInt64 = 150) -> Bool {
        clock.now += gapMs
        // A key that comes later than put-off work finds it done.
        runDueTimers()
        let started = DispatchTime.now().uptimeNanoseconds
        let handled = session.handle(event, client: field)
        timings.append(DispatchTime.now().uptimeNanoseconds - started)
        if !handled { field.appReceives(event) }
        return handled
    }

    @discardableResult
    func type(_ letters: String) -> [Bool] {
        letters.map { letter in
            send(RawKeyEvent(
                kind: .keyDown, keyCode: 0, characters: String(letter),
                charactersIgnoringModifiers: String(letter)))
        }
    }

    @discardableResult
    func press(_ keyCode: UInt16) -> Bool {
        send(RawKeyEvent(kind: .keyDown, keyCode: keyCode))
    }

    /// A Shift key pressed and released, 80 ms apart, then a pause. With
    /// `keyBetween` that key is pressed while Shift is down; with `keyAfter`
    /// the app passes it on 30 ms after Shift went up (a late key).
    func tapShift(left: Bool, keyBetween: RawKeyEvent? = nil, keyAfter: RawKeyEvent? = nil) {
        let keyCode = left ? KeyTranslator.KeyCode.leftShift : KeyTranslator.KeyCode.rightShift
        send(RawKeyEvent(
            kind: .flagsChanged, keyCode: keyCode,
            modifierFlags: NSEvent.ModifierFlags.shift.rawValue | Self.shiftBit(left: left)))
        if let keyBetween { send(keyBetween, gapMs: 30) }
        send(RawKeyEvent(kind: .flagsChanged, keyCode: keyCode, modifierFlags: 0), gapMs: 80)
        if let keyAfter { send(keyAfter, gapMs: 30) }
        pause(300)
    }

    static func shiftBit(left: Bool) -> UInt { left ? 0x2 : 0x4 }

    /// A key typed with Shift held, as the app reports it.
    static func shifted(_ character: String, left: Bool) -> RawKeyEvent {
        RawKeyEvent(
            kind: .keyDown, keyCode: 0, characters: character,
            charactersIgnoringModifiers: character.lowercased(),
            modifierFlags: NSEvent.ModifierFlags.shift.rawValue | shiftBit(left: left))
    }
}

private enum Key {
    static let tab: UInt16 = KeyTranslator.KeyCode.tab
    static let space: UInt16 = 49
    static let `return`: UInt16 = 36
    static let backspace: UInt16 = 51
    static let escape: UInt16 = 53
    static let pageDown: UInt16 = 121
    static let down: UInt16 = 125
    static let f5 = RawKeyEvent(
        kind: .keyDown, keyCode: 96, characters: "\u{F708}", charactersIgnoringModifiers: "\u{F708}",
        modifierFlags: NSEvent.ModifierFlags.shift.rawValue | 0x2)
}

/// Checks of a built bundle that need no input method selected: the engine and
/// dictionaries of the bundle, a text field in memory and a temporary user
/// folder. Everything typed is fixed test input, so it may be printed.
public enum SelfTest {
    private static func temporaryUserFolder() -> String {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("hoho-type-selftest-\(UUID().uuidString)", isDirectory: true).path
    }

    private static func openEngine(dictionaryFolder: String, userFolder: String) -> (Engine, Double)? {
        let files = (try? FileManager.default.contentsOfDirectory(atPath: dictionaryFolder))?.count ?? 0
        print("dictionary folder: \(dictionaryFolder) (\(files) files)")
        let started = DispatchTime.now().uptimeNanoseconds
        do {
            let engine = try Engine(dictionaryFolder: dictionaryFolder, userFolder: userFolder)
            let milliseconds = Double(DispatchTime.now().uptimeNanoseconds - started) / 1e6
            print("engine: \(engine.isStub ? "the stand-in (not the real engine)" : "real")")
            return (engine, milliseconds)
        } catch {
            print("engine did not open: \((error as? EngineOpenError)?.message ?? String(describing: error))")
            return nil
        }
    }

    // MARK: Self-test

    public static func run(dictionaryFolder: String) -> Bool {
        print("hoho type self-test: fixed test input, a text field in memory, a temporary user folder")
        let userFolder = temporaryUserFolder()
        defer { try? FileManager.default.removeItem(atPath: userFolder) }
        guard let (engine, _) = openEngine(dictionaryFolder: dictionaryFolder, userFolder: userFolder)
        else { return false }

        var failures = 0
        func check(_ passed: Bool, _ what: String) {
            print("   [\(passed ? "ok" : "FAILED")] \(what)")
            if !passed { failures += 1 }
        }
        func show(_ typist: Typist) {
            print("   field: \(typist.field.rendering)")
            print("   menu:  \(typist.display.describe())")
            print("   mode:  \(typist.session.reportedMode.rawValue)")
            print("   badge: \(typist.status.shown.last?.label ?? "none")")
        }

        let offset = TimeZone.current.secondsFromGMT() / 60
        engine.syncTimeZone(offsetMinutes: offset)
        print("\n0. time zone")
        check(
            (engine.settings()["utc_offset_minutes"] as? NSNumber)?.intValue == offset,
            "the engine holds the time zone the shell told it (\(offset) minutes)")

        let mixed = Typist(engine: engine, mode: InputModes.mixed)

        print("\n1. mixed: type n, e, i")
        let used = mixed.type("nei")
        print("   used by the engine: \(used)")
        show(mixed)
        check(used == [true, true, true], "the engine used every letter")
        // The real engine shows the first candidate and the letters with the
        // menu; the stand-in shows the letters.
        let shownFirst = engine.isStub ? "nei" : mixed.display.list?.items.first?.text ?? ""
        check(!shownFirst.isEmpty && mixed.field.markedString == shownFirst && mixed.field.string == shownFirst,
              "\(shownFirst) shows as text being typed")
        check(engine.isStub || mixed.display.list?.input == "nei", "the menu shows the letters nei")
        check((mixed.display.list?.items.count ?? 0) > 0, "a menu is shown")
        let first = mixed.display.list?.items.first?.text ?? ""

        print("\n2. space")
        check(mixed.press(Key.space), "the engine used the key")
        show(mixed)
        check(mixed.field.marked == nil && mixed.field.string == first && !first.isEmpty,
              "the first candidate (\(first)) is in the field and nothing is being typed")
        check(mixed.display.list == nil, "the menu is gone")

        print("\n3. Backspace straight after")
        check(!mixed.press(Key.backspace), "the key goes to the app")
        show(mixed)
        let kept = String(first.dropLast())
        check(mixed.field.string == kept && mixed.field.marked == nil && mixed.display.list == nil,
              "the app deleted one character; nothing is being typed and no menu")

        print("\n3b. Backspace straight after, with \"backspace_takes_back\" on")
        check(engine.setSettings(["backspace_takes_back": true]), "the engine took the setting")
        mixed.type("nei")
        mixed.press(Key.space)
        check(mixed.press(Key.backspace), "the engine used the key")
        show(mixed)
        let again = mixed.field.markedString ?? ""
        check(!again.isEmpty && mixed.field.string == kept + again
                && (engine.isStub ? again == "nei" : mixed.display.list?.input == "nei"),
              "the committed text is taken back and the letters are being typed again")
        check((mixed.display.list?.items.count ?? 0) > 0, "the menu is back")
        engine.setSettings(["backspace_takes_back": false])

        print("\n4. Escape")
        check(mixed.press(Key.escape), "the engine used the key")
        show(mixed)
        check(mixed.field.string == kept && mixed.display.list == nil,
              "the letters are gone and the menu too")

        print("\n5. click the second candidate of h, a, i")
        mixed.type("hai")
        show(mixed)
        let second = mixed.display.list?.items.dropFirst().first?.text ?? ""
        mixed.session.choose(index: 1, client: mixed.field)
        show(mixed)
        check(!second.isEmpty && mixed.field.string.hasPrefix(kept + second),
              "the clicked candidate (\(second)) is in the field")
        if mixed.field.marked != nil { mixed.press(Key.escape) }

        print("\n5b. left and right Shift pressed alone, settings as they come (\"none\")")
        let requests = mixed.field.requestedModes.count
        mixed.tapShift(left: true)
        mixed.tapShift(left: false)
        show(mixed)
        check(mixed.session.reportedMode == .mixed && mixed.field.requestedModes.count == requests,
              "nothing happens: the mode stays mixed and the menu bar icon is not asked to change")

        print("\n6. left Shift pressed alone, with \"left_shift\": \"english\"")
        check(engine.setSettings(["left_shift": "english", "right_shift": "next"]),
              "the engine took the settings")
        mixed.tapShift(left: true)
        show(mixed)
        check(mixed.session.reportedMode == .english, "the engine reports English")
        check(mixed.field.requestedModes.last == InputModes.english,
              "the shell asked the system for the English entry (the menu bar icon)")
        if mixed.field.showsInputSourceIndicator {
            check(mixed.status.shown.last?.modeMark != "英", "no second English badge next to the system indicator")
        } else {
            check(mixed.status.shown.last?.modeMark == "英", "the badge next to the caret says 英")
        }
        let before = mixed.field.string
        let english = mixed.type("ok")
        print("   used by the engine: \(english)")
        show(mixed)
        check(mixed.field.string == before + "ok" && mixed.field.marked == nil && mixed.display.list == nil,
              "o, k arrive in the field as typed, with no menu")

        print("\n7. left Shift pressed alone again")
        mixed.tapShift(left: true)
        show(mixed)
        check(mixed.session.reportedMode == .mixed, "the engine reports mixed")
        check(mixed.field.requestedModes.last == InputModes.mixed, "the shell asked the system for the mixed entry")

        print("\n7b. left and right Shift with side bits but no key code")
        for left in [true, false] {
            let flags = NSEvent.ModifierFlags.shift.rawValue | Typist.shiftBit(left: left)
            mixed.send(RawKeyEvent(kind: .flagsChanged, keyCode: 0, modifierFlags: flags))
            mixed.send(RawKeyEvent(kind: .flagsChanged, keyCode: 0), gapMs: 80)
            mixed.pause(300)
            check(mixed.session.reportedMode == (left ? .english : .mixed),
                  left ? "left Shift switched to English" : "right Shift switched back to mixed")
        }

        print("\n8. left Shift held while F5 is pressed")
        mixed.tapShift(left: true, keyBetween: Key.f5)
        show(mixed)
        check(mixed.session.reportedMode == .mixed, "it does not count as Shift pressed alone")

        print("\n8b. Shift held for ? and for T, with both Shift settings on")
        var text = mixed.field.string
        mixed.tapShift(left: false, keyBetween: Typist.shifted("?", left: false))
        show(mixed)
        check(mixed.session.reportedMode == .mixed && mixed.field.string == text + "?",
              "right Shift with ?: ? is typed and the mode stays mixed")
        mixed.tapShift(left: true, keyBetween: Typist.shifted("T", left: true))
        show(mixed)
        check(mixed.session.reportedMode == .mixed && mixed.field.markedString == "T",
              "left Shift with T: T is being typed and the mode stays mixed")
        mixed.press(Key.escape)

        print("\n8c. ? passed on by the app 30 ms after the right Shift went up")
        text = mixed.field.string
        if engine.isStub {
            print("   (skipped: the stand-in engine switches at the release)")
        } else {
            mixed.tapShift(left: false, keyAfter: Typist.shifted("?", left: false))
            show(mixed)
            check(mixed.session.reportedMode == .mixed && mixed.field.string == text + "?",
                  "? is typed and the mode stays mixed")
            mixed.tapShift(left: true, keyAfter: Typist.shifted("T", left: true))
            show(mixed)
            check(mixed.session.reportedMode == .mixed && mixed.field.markedString == "T",
                  "a late T is being typed and the mode stays mixed")
            mixed.press(Key.escape)
        }

        print("\n8d. the space after an English word: type h, e, l, l, o, space, then Shift+?")
        text = mixed.field.string
        if engine.isStub {
            print("   (skipped: the stand-in engine adds no space)")
        } else {
            mixed.type("hello")
            let word = mixed.display.list?.items.first?.text ?? ""
            mixed.press(Key.space)
            show(mixed)
            check(mixed.field.string == text + word + " " && mixed.field.marked == nil,
                  "\(word) and a space are in the field as text, nothing is being typed")
            mixed.send(Typist.shifted("?", left: true))
            show(mixed)
            check(mixed.field.string == text + word + "?", "the space is gone before ?")
            mixed.press(Key.space)
            mixed.type("hello")
            mixed.press(Key.space)
            mixed.press(Key.space)
            show(mixed)
            let after = mixed.field.string.dropFirst((text + word + "? ").count)
            check(after.lowercased() == "hello " && mixed.field.marked == nil,
                  "a second space right after the word adds nothing")

            print("   then h, e, l, l, o, space, n, g, o, and the digit of the first Chinese candidate")
            mixed.type("hello")
            mixed.press(Key.space)
            let spaced = mixed.field.string
            mixed.type("ngo")
            show(mixed)
            let marked = mixed.field.markedString ?? ""
            check(spaced.hasSuffix(" ") && marked.hasPrefix(" ") && marked.count > 1
                    && mixed.field.string == spaced.dropLast() + marked
                    && (engine.isStub ? marked == " ngo" : mixed.display.list?.input == "ngo"),
                  "the space has left the text for the start of what is being typed")
            let items = mixed.display.list?.items ?? []
            let index = items.firstIndex { !$0.text.unicodeScalars.contains(where: \.isASCII) }
            let chinese = index.map { items[$0].text } ?? ""
            if let index {
                let digit = String(index + 1)
                mixed.send(RawKeyEvent(
                    kind: .keyDown, keyCode: 18, characters: digit, charactersIgnoringModifiers: digit))
            }
            show(mixed)
            check(!chinese.isEmpty && !chinese.unicodeScalars.contains(where: \.isASCII)
                    && mixed.field.string == spaced.dropLast() + chinese && mixed.field.marked == nil,
                  "\(chinese) follows the word with no space")
        }

        print("\n8e. Control+. full, automatic, half")
        let badges = mixed.status.shown.count
        let control = RawKeyEvent(
            kind: .keyDown, keyCode: 47, characters: ".", charactersIgnoringModifiers: ".",
            modifierFlags: NSEvent.ModifierFlags.control.rawValue)
        let toggled = mixed.send(control)
        show(mixed)
        let width = mixed.session.state?.punctuation
        check(toggled, "the engine used Control+.")
        check(mixed.status.shown.count == badges + 1 && mixed.status.shown.last?.punctuation == width,
              "the badge shows the new punctuation width (\(width?.rawValue ?? "none"))")
        mixed.send(control)
        show(mixed)
        check(mixed.session.state?.autoPunctuation == true, "pressed again, automatic punctuation returns")
        mixed.send(control)
        check(mixed.session.state?.punctuation == .half && mixed.session.state?.autoPunctuation == false,
              "one more press gives fixed half-width punctuation")

        print("\n9. mixed: type n, i, h, o, n, g, o")
        mixed.type("nihongo")
        show(mixed)
        check(mixed.display.offers("日本語"), "日本語 is in the menu")
        mixed.press(Key.escape)

        print("\n10. losing focus while typing n, e")
        mixed.type("ne")
        mixed.session.finish(client: mixed.field)
        show(mixed)
        check(mixed.field.marked == nil && mixed.display.list == nil, "what was shown is committed and the menu is gone")

        print("\n11. picking English, then Chinese, in hoho type's own menu")
        mixed.session.chooseMode(.english, client: mixed.field)
        show(mixed)
        check(mixed.session.reportedMode == .english, "the engine reports English")
        mixed.session.chooseMode(.mixed, client: mixed.field)
        show(mixed)
        check(mixed.session.reportedMode == .mixed, "the engine reports mixed")

        let tabbing = Typist(engine: engine, mode: InputModes.mixed)
        print("\n12. Tab")
        check(!tabbing.press(Key.tab), "the key goes to the app")
        show(tabbing)
        check(tabbing.field.string == "\t", "the app typed a tab")

        if !engine.isStub {
            print("\n13. customize a mixed candidate without committing")
            check(engine.setSettings(["primary": "quick", "inline_candidate": true]), "Quick with inline candidates")
            let typing = Typist(engine: engine, mode: InputModes.mixed)
            typing.type("hi")
            // Find the current row in the bundled dictionary, including later pages.
            var row: Int?
            for _ in 0..<(typing.display.list?.pageCount ?? 0) {
                guard let page = typing.display.list else { break }
                row = page.items.firstIndex { $0.text == "我" && $0.canCustomize }
                if row != nil || page.page + 1 >= page.pageCount || !typing.press(Key.pageDown) { break }
            }
            if let row {
                check(typing.session.setPreference(index: row, action: .always, client: typing.field),
                      "pinned 我 for hi")
                check(typing.display.list?.items.first?.text == "我" && typing.display.list?.input == "hi"
                        && typing.field.markedString == "我" && typing.field.string == "我",
                      "the first row and marked text changed together")
                let pin = typing.display.list?.items.first
                check(pin?.note == "速成" && pin?.pinned == true && pin?.preference == "always",
                      "an explicit pin retains its Quick source")
                typing.press(Key.escape)
                check(typing.field.string.isEmpty, "nothing was committed")
                let next = Typist(engine: engine, mode: InputModes.mixed)
                next.type("hi")
                check(next.display.list?.items.first?.text == "我" && next.field.markedString == "我"
                        && engine.preferences() == [CandidatePreference(key: "hi", text: "我", action: .always)],
                      "the pin is still first in a new field")
                check(engine.codes(for: "我")?.contains { $0.reading == "quick" && $0.key == "hi" } == true,
                      "looking up 我 returns the Quick code hi")
                next.press(Key.escape)
                check(engine.setPreference(key: "hi", text: "我", action: .reset) && engine.preferences() == [],
                      "removing the pin leaves no custom entries")
            } else {
                check(false, "我 is a customizable candidate for hi")
            }

            print("\n14. optional languages, names, and automatic punctuation")
            check(engine.setSettings([
                "extra_languages": TypingSettings.extraLanguageNames,
                "auto_punctuation": true, "english_space": "off",
            ]), "enable the optional dictionaries")
            for (code, expected) in [
                ("alange", "A. Lange & Söhne"), ("soehne", "Söhne"),
                ("francais", "français"), ("manana", "mañana"), ("citta", "città"),
                ("gksrmf", "한글"), ("jkrowling", "J. K. Rowling"), ("newyork", "New York"),
            ] {
                let sample = Typist(engine: engine, mode: InputModes.mixed)
                sample.type(code)
                check(sample.display.offers(expected), "\(code) offers \(expected)")
                sample.press(Key.escape)
            }
            for (code, expected) in [
                ("alange", "A. Lange & Söhne,"), ("nihongo", "日本語、"), ("gksrmf", "한글,"),
            ] {
                let sample = Typist(engine: engine, mode: InputModes.mixed)
                sample.type(code)
                sample.type(",")
                check(sample.field.string == expected, "comma after \(code) gives \(expected)")
            }

            print("\n15. punctuation for shared Han characters")
            check(engine.setSettings([
                "context_order": false, "prefer_japanese_comma": true,
            ]), "Japanese comma when ambiguous, independent of ranking")
            for (before, expected) in [("", "愛、"), ("これは", "これは愛、"), ("我", "我愛，")] {
                let sample = Typist(engine: engine, mode: InputModes.mixed)
                sample.field.insertText(before, replacementRange: NSRange(location: 0, length: 0))
                sample.type("bbpe,")
                check(sample.field.string == expected, "shape input gives \(expected)")
            }
            check(engine.setSettings(["prefer_japanese_comma": false]), "Chinese fallback")
            for (before, expected) in [("", "愛，"), ("これは", "これは愛、"), ("我", "我愛，")] {
                let sample = Typist(engine: engine, mode: InputModes.mixed)
                sample.field.insertText(before, replacementRange: NSRange(location: 0, length: 0))
                sample.type("ai")
                if let index = sample.display.list?.items.firstIndex(where: { $0.text == "愛" }) {
                    sample.type(String(index + 1))
                    sample.type(",")
                }
                check(sample.field.string == expected, "shared reading gives \(expected)")
            }

            print("\n16. repeated selection in Quick")
            check(engine.setSettings([
                "primary": "quick", "learning": true, "pin_after": 3, "lock_after": 3,
                "context_order": false,
            ]), "enable learning with the default thresholds")
            func afterYou() -> Typist {
                let sample = Typist(engine: engine, mode: InputModes.mixed)
                sample.field.insertText("你", replacementRange: NSRange(location: 0, length: 0))
                sample.type("hi")
                return sample
            }
            for (text, count) in [("的", 10), ("我", 6), ("的", 2)] {
                var committed = 0
                for _ in 0..<count {
                    let sample = afterYou()
                    guard let i = sample.display.list?.items.firstIndex(where: { $0.text == text }) else {
                        sample.press(Key.escape)
                        break
                    }
                    if i == 0 { sample.press(Key.space) } else { sample.type(String(i + 1)) }
                    if sample.field.string == "你" + text && sample.field.markedString == nil {
                        committed += 1
                    }
                }
                check(committed == count, "committed \(text) \(count) times")
            }
            let learned = afterYou()
            check(engine.preferences() == [] && learned.display.list?.items.first?.text == "我"
                    && learned.field.markedString == "我",
                  "the menu and inline text keep 我 after two 的 without a custom preference")
            let first = learned.display.list?.items.first
            check(first?.pinned == false && first?.note == "速成" && (first?.pickCount ?? 0) >= 6,
                  "learned choices report their count without a manual pin")
            learned.press(Key.escape)

            print("\n17. Japanese negative verb forms")
            check(engine.setSettings(["learning": false]), "compare forms without changing their rank")
            for (slot, expected) in [(3, "わかりません"), (4, "わからぬ")] {
                let sample = Typist(engine: engine, mode: InputModes.mixed)
                sample.type("wakaranai")
                check(sample.field.markedString == "わからない"
                        && sample.display.list?.items.prefix(4).map(\.text)
                            == ["わからない", "分からない", "わかりません", "わからぬ"],
                      "literal forms and alternatives share the first page")
                sample.type(String(slot))
                check(sample.field.string == expected && sample.field.markedString == nil,
                      "selecting \(slot) commits \(expected)")
            }

            print("\n18. Japanese grammar in mixed typing")
            let verb = Typist(engine: engine, mode: InputModes.mixed)
            verb.type("taberu")
            check(verb.display.list?.items.prefix(6).map(\.text)
                    == ["食べる", "たべる", "食べます", "食べた", "食べて", "食べない"],
                  "common forms follow the two literal spellings")
            verb.type("3")
            check(verb.field.string == "食べます" && verb.field.markedString == nil,
                  "the third candidate commits 食べます")

            print("\n19. Japanese and regional phrases, names and models")
            for (code, expected) in [
                ("wakatta", "わかりました"), ("sushiwotaberu", "寿司を食べます"),
                ("oishii", "美味しかった"), ("kirei", "きれいです"),
                ("yarimasunee", "やりますねぇ"), ("yajuusenpai", "野獣先輩"),
                ("lingking", "0傾"), ("gadian", "尬電"),
                ("naoyahida", "NAOYA HIDA & Co."), ("fujixvi", "FUJIFILM X100VI"),
                ("yamamotoyohji", "Yohji Yamamoto"), ("kyoutostation", "Kyōto Station"),
            ] {
                let sample = Typist(engine: engine, mode: InputModes.mixed)
                sample.type(code)
                check(sample.display.offers(expected), "\(code) offers \(expected)")
                sample.press(Key.escape)
            }

            print("\n20. candidate sources and display modes")
            check(engine.setPreference(key: "hi", text: "你好！", action: .always),
                  "create a personal entry in the temporary dictionary")
            let custom = Typist(engine: engine, mode: InputModes.mixed)
            custom.type("hi")
            if let list = custom.display.list {
                check(list.items.first?.note == "自訂" && list.items.first?.pinned == true
                        && list.items.allSatisfy { !$0.note.isEmpty },
                      "personal and dictionary candidates all have source labels")
                let view = CandidateView()
                view.update(list)
                check(view.settings.sourceLabels == .full && view.layout.rows.allSatisfy { $0.note != nil }
                        && view.layout.rows.first?.pin != nil, "source labels are visible by default")
                let full = view.bounds.size
                view.settings.sourceLabels = .compact
                check(view.bounds.size == full && view.layout.rows.first?.note != nil
                        && view.layout.rows.contains { $0.note == nil }, "compact keeps a stable menu")
                view.settings.sourceLabels = .off
                check(view.layout.rows.allSatisfy { $0.note == nil && $0.pin == nil } && view.list == list,
                      "hiding sources keeps the original candidates")
            } else {
                check(false, "candidate list is available")
            }
            custom.press(Key.escape)

            print("\n21. homophone search and alternate codes")
            check(engine.setSettings(["homophones": "jyutping", "code_hint": "both",
                                      "primary": "quick", "learning": true, "script": "traditional"]),
                  "Cantonese homophones and both code hints")
            let sounds = Typist(engine: engine, mode: InputModes.mixed)
            let shortcut = RawKeyEvent(
                kind: .keyDown, keyCode: Key.space, characters: " ", charactersIgnoringModifiers: " ",
                modifierFlags: NSEvent.ModifierFlags.shift.rawValue)
            sounds.type("nw")
            let original = sounds.display.list
            check(original?.items.first?.text == "陳" && original?.items.first?.codeHint == "倉 nldw",
                  "Quick input offers the Cangjie code")
            sounds.tapShift(left: true, keyBetween: shortcut)
            let homophone = sounds.display.list?.items.first
            check(sounds.field.markedString == "塵" && sounds.display.list?.input == "陳 · can4"
                    && homophone?.note == "粵同音" && homophone?.codeHint == "速 ig · 倉 ipg",
                  "Shift+Space previews a same-tone choice without committing")
            for _ in 0..<3 { sounds.press(Key.down) }
            let changedTone = sounds.display.list?.items.dropFirst(3).first
            check(sounds.field.markedString == "疹" && sounds.display.list?.input == "陳 · can2"
                    && changedTone?.note == "變調 can2" && changedTone?.codeHint == "速 kh · 倉 kohh",
                  "the highlighted changed tone has its own reading and shape codes")
            sounds.press(Key.escape)
            check(sounds.display.list == original && sounds.field.markedString == "陳",
                  "Escape restores the original page")
            sounds.tapShift(left: false, keyBetween: shortcut)
            sounds.type("1")
            check(sounds.field.string == "塵" && sounds.field.marked == nil,
                  "right Shift+Space and 1 commit only the homophone")
            check(engine.setSettings(["homophones": "pinyin", "code_hint": "off"]),
                  "Mandarin homophones without code hints")
            sounds.type("nw")
            check(sounds.field.markedString == "陳", "the original code still selects 陳")
            sounds.tapShift(left: true, keyBetween: shortcut)
            check(sounds.display.list?.items.prefix(4).map(\.text) == ["沉", "臣", "晨", "塵"]
                    && sounds.display.list?.input == "陳 · chen2"
                    && sounds.display.list?.items.allSatisfy { $0.codeHint == nil } == true,
                  "Mandarin choices match chen2 and respect disabled hints")
            sounds.press(Key.escape)
            sounds.press(Key.escape)

            print("\n22. double Shift and a delayed homophone shortcut")
            check(engine.setSettings(["homophones": "jyutping", "left_shift": "double_english",
                                      "right_shift": "double_english"]), "double Shift on either side")
            let gestures = Typist(engine: engine, mode: InputModes.mixed)
            func shiftEdge(_ left: Bool, down: Bool) {
                let code = left ? KeyTranslator.KeyCode.leftShift : KeyTranslator.KeyCode.rightShift
                let flags = NSEvent.ModifierFlags.shift.rawValue | Typist.shiftBit(left: left)
                gestures.send(RawKeyEvent(kind: .flagsChanged, keyCode: code,
                                          modifierFlags: down ? flags : 0), gapMs: 80)
            }
            for left in [true, false] {
                gestures.type("nw")
                shiftEdge(left, down: true)
                shiftEdge(left, down: false)
                gestures.pause(230)
                check(gestures.session.reportedMode == .mixed && gestures.field.markedString == "陳",
                      "single Shift keeps the character marked after the late-key window")
                gestures.send(shortcut, gapMs: 20)
                check(gestures.field.markedString == "塵" && gestures.display.list?.input == "陳 · can4",
                      "late Shift+Space opens homophones without switching")
                gestures.press(Key.escape)
                shiftEdge(left, down: true)
                gestures.pause(700)
                shiftEdge(left, down: true)
                gestures.send(shortcut, gapMs: 30)
                shiftEdge(left, down: false)
                gestures.pause(300)
                check(gestures.session.reportedMode == .mixed && gestures.field.markedString == "塵",
                      "holding Shift with repeated flags still opens homophones")
                gestures.press(Key.escape)
                for _ in 0..<2 {
                    shiftEdge(left, down: true)
                    shiftEdge(left, down: false)
                }
                gestures.send(shortcut, gapMs: 210)
                check(gestures.session.reportedMode == .mixed && gestures.field.markedString == "塵",
                      "a delayed homophone Space after a prior Shift tap does not switch the mode")
                gestures.press(Key.escape)
                gestures.press(Key.escape)
                check(gestures.field.string.isEmpty, "no code or candidate was committed")
            }
            let beforeSwitch = gestures.status.shown.count
            for left in [true, false] {
                for _ in 0..<2 {
                    shiftEdge(left, down: true)
                    shiftEdge(left, down: false)
                }
                gestures.pause(200)
                check(gestures.session.reportedMode == (left ? .english : .mixed),
                      left ? "two left taps select English" : "two right taps restore mixed typing")
            }
            check(gestures.status.shown.count == beforeSwitch + (gestures.field.showsInputSourceIndicator ? 0 : 2),
                  "double Shift never duplicates the system input source indicator")
            for expected in [EngineReply.Mode.english, .mixed] {
                for _ in 0..<2 {
                    let down = RawKeyEvent(kind: .flagsChanged, keyCode: 0,
                                           modifierFlags: NSEvent.ModifierFlags.shift.rawValue)
                    gestures.send(down, gapMs: 405)
                    gestures.send(down, gapMs: 1)
                    gestures.send(RawKeyEvent(kind: .flagsChanged, keyCode: 0), gapMs: 70)
                }
                gestures.pause(220)
                check(gestures.session.reportedMode == expected && gestures.field.string.isEmpty,
                      "empty field accepts a double tap without side bits or a key code")
            }

            print("\n23. Everyday typing in an isolated text field")
            check(engine.setSettings([
                "left_shift": "english", "right_shift": "english", "english_space": "off",
                "primary": "quick", "script": "traditional", "translation": "manual",
                "smart_alphanumeric": true, "quick_phrases": true, "paired_punctuation": true,
                "auto_punctuation": true, "learning": true,
            ]), "daily settings accepted")
            gestures.type("hi")
            check(gestures.field.marked != nil, "letters are marked before the first tap")
            for _ in 0..<2 {
                shiftEdge(true, down: true)
                shiftEdge(true, down: false)
            }
            gestures.pause(350)
            check(gestures.field.string == "hi" && gestures.field.marked == nil &&
                  gestures.session.reportedMode == .mixed,
                  "two quick single taps commit the letters once and return to mixed typing")
            let daily = Typist(engine: engine, mode: InputModes.mixed)
            for left in [false, true] {
                daily.tapShift(left: left)
                check(daily.session.reportedMode == .english, "a single tap selects direct English")
                check(daily.type("ok").allSatisfy { !$0 } && daily.field.marked == nil,
                      "English bypasses composition and suggestions")
                daily.tapShift(left: left)
                check(daily.session.reportedMode == .mixed, "one tap back to mixed")
                daily.type("nw")
                daily.tapShift(left: left, keyBetween: shortcut)
                check(daily.field.markedString == "塵" && daily.session.reportedMode == .mixed,
                      "Shift+Space takes precedence over a single tap")
                daily.press(Key.escape)
                daily.press(Key.escape)
            }
            let model = Typist(engine: engine, mode: InputModes.mixed)
            model.type("iphone16")
            check(model.field.string == "iPhone 16", "model digits were preserved")
            let places = Typist(engine: engine, mode: InputModes.mixed)
            places.type("kwuntong")
            check(places.display.offers("觀塘") && places.display.offers("Kwun Tong"), "local names in both languages")
            places.press(Key.escape)
            for click in [false, true] {
                let zip = Typist(engine: engine, mode: InputModes.mixed)
                zip.type("1000005")
                check(zip.field.string == "1000005" && zip.display.list?.highlighted == 0
                      && zip.display.offers("東京都千代田区丸の内"),
                      "seven digits remain literal until an address is chosen")
                if click {
                    zip.session.choose(index: 0, client: zip.field)
                } else {
                    zip.press(Key.space)
                }
                check(zip.field.string == "東京都千代田区丸の内" && zip.field.marked == nil,
                      "postal selection with IMK absent range, click = \(click)")
            }
            let priorOrder = engine.settings()
            for preferJapanese in [true, false] {
                check(engine.setSettings(["japanese_context_order": preferJapanese,
                                          "english_context_order": !preferJapanese]),
                      "independent Japanese and English context switches accepted")
                let context = Typist(engine: engine, mode: InputModes.mixed)
                context.field.insertText("これは", replacementRange: notFoundRange)
                context.type("ha")
                check((context.display.list?.items.first?.text == "は") == preferJapanese,
                      "Japanese context priority follows its own switch")
                context.press(Key.escape)
            }
            check(engine.setSettings(["english_context_order": priorOrder["english_context_order"] ?? true,
                                      "japanese_context_order": priorOrder["japanese_context_order"] ?? true]),
                  "restored context switches in the fixture")
            let script = Typist(engine: engine, mode: InputModes.mixed)
            let conversionKey = RawKeyEvent(kind: .keyDown, keyCode: 3, characters: "\u{6}",
                charactersIgnoringModifiers: "F", modifierFlags: NSEvent.ModifierFlags([.shift, .control]).rawValue)
            let traditional = "上文保留繁體\n收到資料，謝謝你！🙂"
            let simplified = "上文保留繁體\n收到资料，谢谢你！🙂"
            script.field.insertText(traditional, replacementRange: notFoundRange)
            let scriptSetting = engine.settings()["script"] as? String
            script.tapShift(left: true, keyBetween: conversionKey)
            check(script.field.string == simplified && script.session.reportedMode == .mixed,
                  "Ctrl+Shift+F converts the current line without switching mode")
            check(script.send(conversionKey) && script.field.string == traditional, "exact restoration after conversion")
            check((engine.settings()["script"] as? String) == scriptSetting, "conversion keeps the default script")
            let reply = Typist(engine: engine, mode: InputModes.mixed)
            reply.field.insertText("头发，发展，皇后，回复", replacementRange: notFoundRange)
            check(reply.send(conversionKey) && reply.field.string == "頭髮，發展，皇后，回覆",
                  "simplified text uses the longest matching Traditional phrase")
            let alternate = Typist(engine: engine, mode: InputModes.mixed)
            alternate.type("0680546")
            alternate.press(Key.down)
            alternate.press(Key.space)
            check(alternate.field.string == "北海道夕張市南部菊水町", "postal selection of second address with one Down")
            let direct = Typist(engine: engine, mode: InputModes.mixed)
            direct.field.insertText("地址：", replacementRange: notFoundRange)
            direct.field.reportsCaret = false
            direct.type(";100-0005")
            direct.press(Key.space)
            check(direct.field.string == "地址：東京都千代田区丸の内" && direct.field.marked == nil,
                  "direct address insertion without surrounding text")
            for example in [";date", "；time"] {
                let field = Typist(engine: engine, mode: InputModes.mixed)
                field.field.reportsCaret = false
                field.type(example)
                let preview = field.display.list?.items.first?.text
                field.press(Key.space)
                check(preview != nil && field.field.string == preview && field.field.marked == nil,
                      "built-in snippet without surrounding text: \(example)")
            }
            let phrases = Typist(engine: engine, mode: InputModes.mixed)
            check(engine.setSnippet(key: "sig", text: "Regards,\nTest"), "save a shortcut")
            check(engine.snippets()?.contains(QuickPhrase(key: "sig", text: "Regards,\nTest")) == true,
                  "the shortcut is available in settings")
            phrases.type(";sig")
            phrases.press(Key.space)
            check(phrases.field.string == "Regards,\nTest" && phrases.field.marked == nil,
                  "expand text with a line break")
            check(engine.setSnippet(key: "sig", text: ""), "remove the shortcut")
            let controls = Typist(engine: engine, mode: InputModes.mixed)
            let controlFlag = NSEvent.ModifierFlags.control.rawValue
            controls.type("input")
            check(!controls.display.offers("輸入"), "translations stay out of the ordinary menu")
            controls.send(RawKeyEvent(kind: .keyDown, keyCode: 17, characters: "t",
                                      charactersIgnoringModifiers: "t", modifierFlags: controlFlag))
            check(controls.display.offers("輸入"), "show the selected word's translations on demand")
            controls.press(Key.escape)
            controls.press(Key.escape)
            controls.type("ngodei")
            controls.press(Key.space)
            check(engine.learningInfo(key: "ngodei")?.contains(where: { $0.text == "我哋" }) == true,
                  "the learning inspector reads this code")
            controls.send(RawKeyEvent(kind: .keyDown, keyCode: Key.backspace, modifierFlags: controlFlag))
            check(controls.field.markedString == "我哋" && controls.display.offers("我哋"),
                  "Control+Backspace restores the original input")
            controls.press(Key.escape)
            controls.type("ngodei")
            controls.press(Key.space)
            check(engine.resetLearning(key: "ngodei") && engine.learningInfo(key: "ngodei")?.isEmpty == true,
                  "reset one code")
            let brackets = Typist(engine: engine, mode: InputModes.mixed)
            brackets.type("[")
            check(brackets.field.string == "「」" && brackets.field.selection.location == 1, "caret inside quotes")
            brackets.type("kwuntong")
            brackets.press(Key.space)
            brackets.press(Key.tab)
            check(brackets.field.string == "「觀塘」" && brackets.field.marked == nil, "Tab leaves the pair once")

            let url = Typist(engine: engine, mode: InputModes.mixed)
            url.type("x.com")
            check(url.field.string == "x.com" && url.field.marked == nil, "a short domain stays literal")
            let embedded = Typist(engine: engine, mode: InputModes.mixed)
            embedded.field.insertText("加入到", replacementRange: notFoundRange)
            embedded.type("google.com")
            check(embedded.field.string == "加入到google.com", "a domain after Chinese stays half-width")
            embedded.press(Key.space)
            check(embedded.field.string == "加入到google.com" && embedded.field.marked == nil,
                  "confirm the domain without adding a space")
            let sentenceEnd = Typist(engine: engine, mode: InputModes.mixed)
            sentenceEnd.field.insertText("我開完", replacementRange: notFoundRange)
            sentenceEnd.type("meeting.")
            check(sentenceEnd.field.string == "我開完meeting." && sentenceEnd.field.marked == nil
                  && sentenceEnd.display.list == nil, "the English period is committed with no underline or menu")
            // The test field has no send action. Check the return value as well as the text.
            let hadMark = sentenceEnd.field.marked != nil
            check(sentenceEnd.press(Key.return) == hadMark, "Return is consumed only if a mark is still visible")
            let chineseEnd = Typist(engine: engine, mode: InputModes.mixed)
            chineseEnd.field.insertText("今天", replacementRange: notFoundRange)
            chineseEnd.type(".")
            check(chineseEnd.field.string == "今天。" && chineseEnd.field.marked == nil
                  && chineseEnd.display.list == nil, "the Chinese stop is committed without an underline")
            check(!chineseEnd.press(Key.return), "Return after a Chinese stop goes to the app")
            let returns = [
                RawKeyEvent(kind: .keyDown, keyCode: Key.return),
                RawKeyEvent(kind: .keyDown, keyCode: 76),
                RawKeyEvent(kind: .keyDown, keyCode: 0, characters: "\r"),
                RawKeyEvent(kind: .keyDown, keyCode: 0, characters: "\n"),
                RawKeyEvent(kind: .keyDown, keyCode: 0, characters: "\u{3}"),
            ]
            for (index, key) in returns.enumerated() {
                for suffix in ["c", "com"] {
                    let domain = Typist(engine: engine, mode: InputModes.mixed)
                    domain.field.insertText("加入到", replacementRange: notFoundRange)
                    domain.type("google." + suffix)
                    let expected = "加入到google." + suffix
                    check(domain.field.string == expected && domain.field.markedString == suffix,
                          "only the .\(suffix) suffix is marked (Return case \(index))")
                    check(domain.send(key), "Return confirms .\(suffix) without sending (case \(index))")
                    check(domain.field.string == expected && domain.field.marked == nil && domain.display.list == nil,
                          "confirmed .\(suffix) has no extra stop, space or mark (case \(index))")
                    check(!domain.send(key), "next Return goes to the app (case \(index))")
                }
            }
            let contextual = Typist(engine: engine, mode: InputModes.mixed)
            contextual.type("ylicfj")
            check(contextual.field.markedString == "新資料" && contextual.display.offers("部資料"),
                  "a modifier precedes a noun without losing the other choice")
            contextual.press(Key.space)
            check(contextual.field.string == "新資料", "select the phrase in one step")

            print("\n24. First-use preferences persist in a separate profile")
            let folder = temporaryUserFolder()
            defer { try? FileManager.default.removeItem(atPath: folder) }
            do {
                let first = try Engine(dictionaryFolder: dictionaryFolder, userFolder: folder)
                let settings = TypingSettingsModel { first }
                var draft = WelcomePreferences.suggested(settings.values)
                draft.useChineseOnly()
                draft.primary = "jyutping"
                draft.setInput("cangjie", enabled: false)
                draft.script = "taiwan"
                draft.rightShift = "none"
                check(draft.save(to: first), "accept the whole setup in one write")
                let reopened = try Engine(dictionaryFolder: dictionaryFolder, userFolder: folder)
                let values = TypingSettings(engine: reopened.settings())
                check(values.script == "taiwan" && values.primary == "jyutping"
                      && values.autoPunctuation && values.leftShift == "english" && values.rightShift == "none"
                      && !values.isEnabled("cangjie") && !values.isEnabled("english")
                      && !values.isEnabled("japanese") && !values.isEnabled("brands"),
                      "startup restores chosen methods, script, punctuation and Shift keys")
                let field = Typist(engine: reopened, mode: InputModes.mixed)
                field.type("ngo")
                check(field.display.offers("我"), "chosen input method is ready")
                field.press(Key.escape)
                field.tapShift(left: false)
                check(field.session.reportedMode == .mixed, "disabled right Shift leaves mixed input alone")
                field.tapShift(left: true)
                check(field.session.reportedMode == .english, "left Shift switches to direct English")
            } catch {
                check(false, "open isolated welcome profile")
            }
        }

        print(failures == 0 ? "\nself-test passed" : "\nself-test FAILED: \(failures) check(s)")
        fflush(stdout)
        return failures == 0
    }

    // MARK: Benchmark

    private static let mixedWords = [
        "nei", "hou", "ngo", "hai", "keoi", "dei", "gamjat", "tinhei", "ext", "extraordinary",
        "input", "email", "the", "monday", "wo", "nihao", "zhongwen", "hi", "hqi", "oiar", "date",
        "now", "heart", "nihongo", "kyouhaiitenkidesune", "neihoumaa", "ngodeiheoisikfaan", "dont",
        "iphone", "mtr", "send", "hk", "a", "or", "is",
    ]
    private static let japaneseWords = [
        "nihongo", "nyuuryoku", "toukyou", "kyouhaiitenkidesune",
        "watashihaimanihongowonyuuryokushiteru", "kitte", "yonjuugo", "gogatsumikka",
        "arigatougozaimasu", "konnichiha",
    ]

    private static func summary(_ nanoseconds: [UInt64]) -> String {
        guard !nanoseconds.isEmpty else { return "no keys" }
        let sorted = nanoseconds.sorted()
        func at(_ fraction: Double) -> Double {
            Double(sorted[min(Int(Double(sorted.count) * fraction), sorted.count - 1)]) / 1e6
        }
        return String(
            format: "%d keys   p50 %.3f ms   p90 %.3f ms   p99 %.3f ms   max %.3f ms",
            sorted.count, at(0.50), at(0.90), at(0.99), Double(sorted[sorted.count - 1]) / 1e6)
    }

    private static func memory() -> (footprint: Double, resident: Double)? {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(
            MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let result = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count)
            }
        }
        guard result == KERN_SUCCESS else { return nil }
        return (Double(info.phys_footprint) / 1_048_576, Double(info.resident_size) / 1_048_576)
    }

    /// Times each key from the event arriving to the answer being carried out:
    /// translating the key, reading the text before the caret, the engine,
    /// reading its JSON, changing the field and laying out the candidate
    /// window. Not in it: the calls to a real app and drawing the window.
    public static func benchmark(dictionaryFolder: String, rounds: Int = 20) -> Bool {
        print("hoho type key timing: fixed test input, a text field in memory, a temporary user folder")
        let userFolder = temporaryUserFolder()
        defer { try? FileManager.default.removeItem(atPath: userFolder) }
        guard let (engine, openMs) = openEngine(dictionaryFolder: dictionaryFolder, userFolder: userFolder)
        else { return false }
        print(String(format: "engine open: %.1f ms", openMs))

        // The first layout loads the fonts; it is timed apart from the keys.
        let fontsStarted = DispatchTime.now().uptimeNanoseconds
        CandidateView().update(CandidateList(items: [.init(label: "1", text: "字 あ a", note: "註")]))
        print(String(
            format: "first layout of the candidate window (loads fonts): %.1f ms",
            Double(DispatchTime.now().uptimeNanoseconds - fontsStarted) / 1e6))

        let mixed = Typist(engine: engine, mode: InputModes.mixed)
        for _ in 0..<rounds {
            for word in mixedWords {
                mixed.type(word)
                mixed.press(Key.space)
            }
        }
        print("mixed, each word then space:      " + summary(mixed.timings))
        print(String(format: "  first key after opening: %.3f ms", Double(mixed.timings.first ?? 0) / 1e6))

        let japanese = Typist(engine: engine, mode: InputModes.mixed)
        for round in 0..<rounds {
            for word in japaneseWords {
                japanese.type(word)
                if round == 0 {
                    print("  \(word): \(japanese.field.markedString ?? "(nothing being typed)")")
                }
                japanese.press(Key.space)
            }
        }
        print("Japanese in mixed typing, word then space: " + summary(japanese.timings))
        print("both:                             " + summary(mixed.timings + japanese.timings))

        engine.flush()
        if let memory = memory() {
            print(String(
                format: "memory of this process after the run: footprint %.1f MB, resident %.1f MB",
                memory.footprint, memory.resident))
        }
        return true
    }
}
