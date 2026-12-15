import AppKit
import CHoho

/// The menu the candidate window shows.
public struct CandidateList: Equatable {
    public var items: [EngineReply.Candidate]
    public var highlighted: Int?
    public var page: Int
    public var pageCount: Int
    /// The letters being typed, shown at the bottom left when the text being
    /// typed shows a candidate in their place.
    public var input: String?

    public init(
        items: [EngineReply.Candidate], highlighted: Int? = nil, page: Int = 0, pageCount: Int = 1,
        input: String? = nil
    ) {
        self.items = items
        self.highlighted = highlighted
        self.page = page
        self.pageCount = pageCount
        self.input = input
    }
}

public protocol CandidateDisplay: AnyObject {
    /// `caret` is the screen rectangle the window should sit next to, nil if the app does not tell.
    func show(_ list: CandidateList, near caret: NSRect?)
    func hide()
}

/// Runs `work` after `delay` seconds on the main thread; the returned closure cancels it.
public typealias Scheduler = (_ delay: TimeInterval, _ work: @escaping () -> Void) -> () -> Void

public func mainQueueScheduler(_ delay: TimeInterval, _ work: @escaping () -> Void) -> () -> Void {
    let item = DispatchWorkItem(block: work)
    DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: item)
    return { item.cancel() }
}

/// One text field's conversation with the engine: passes keys in and carries
/// out the answers on the app's text. It holds no typing rules.
///
/// Used from the main thread only.
public final class ClientSession {
    private let engine: EngineSession?
    private let display: CandidateDisplay
    private let status: StatusDisplay?
    private let keyPoster: KeyPoster
    private let clock: () -> UInt64
    private let schedule: Scheduler

    private var translator = KeyTranslator()
    private var hasMarkedText = false
    private var shownPreedit: EngineReply.Preedit?
    private var shownList: CandidateList?
    // The postal menu is anchored to committed digits, not marked text.
    // Remember the absolute offset too: two identical codes may share a suffix.
    private var postalAnchor: (code: String, end: Int)?
    private var lastConversion: ChineseConversion?
    private var cancelConversionExpiry: (() -> Void)?
    /// Text this session inserted last and nothing else has touched since. Kept in
    /// memory only, to check the app's caret before removing characters.
    private var ownTail = ""
    private var justCommitted = false
    private var caretIsImplausible = false

    /// The mode the engine last reported to this session. The way of typing
    /// belongs to the engine, so another field can change it; this one hears
    /// of it with its next answer (focus asks for one).
    public private(set) var reportedMode: EngineReply.Mode
    /// Mode, the one reading and punctuation of the engine's last answer to
    /// this session; nil before the first.
    public private(set) var state: TypingState?
    /// The system's input menu, shared by every session of the engine.
    private let menu: InputMenuState
    /// An echo later than this is not waited for.
    static let requestEchoTimeoutMs: UInt64 = 2000

    private enum Announce {
        /// Show the status badge when mode, the one reading or punctuation
        /// differ from the answer before.
        case ifChanged
        case always
        case never
    }

    private struct PendingDelete {
        var remaining: Int
        var rest: EngineReply
        var client: TextClient
        var cancelTimeout: () -> Void
    }
    private var pendingDelete: PendingDelete?
    /// How long to wait for the Backspace keys the shell sent to come back.
    static let backspaceTimeout: TimeInterval = 0.3
    /// Cancels the wake the engine asked for (`wakeMs`); nil when none is due.
    private var cancelWake: (() -> Void)?

    /// Tests answer keys with made-up replies here, for answers the stand-in
    /// engine does not give; nil means the engine answers.
    var replyForTesting: ((KeyInput) -> EngineReply?)?

    public var appIdentifier: String? {
        didSet {
            if oldValue != appIdentifier { clearConversion() }
            engine?.setLateEdits(DeleteBefore.editsLate(appIdentifier: appIdentifier))
            engine?.setApp(appIdentifier)
        }
    }
    /// Called after a key the engine used, so the owner can flush when idle.
    public var onActivity: (() -> Void)?

    public static func wallClock() -> UInt64 {
        UInt64(max(Date().timeIntervalSince1970, 0) * 1000)
    }

    /// - Parameter engine: nil when the engine could not be opened; every key then goes to the app.
    public init(
        engine: Engine?, systemModeIdentifier: String, display: CandidateDisplay,
        status: StatusDisplay? = nil,
        keyPoster: KeyPoster, clock: @escaping () -> UInt64 = ClientSession.wallClock,
        schedule: @escaping Scheduler = mainQueueScheduler
    ) {
        self.status = status
        let menu = engine?.inputMenu ?? InputMenuState()
        if menu.systemIdentifier == nil { menu.systemIdentifier = systemModeIdentifier }
        // The entry the shell last told the engine, so a new field never changes
        // the way of typing (the engine changes it when the entry differs). The
        // entry the system shows is not used: it may be one the shell selected
        // only for the icon (English). The first session of an engine starts
        // mixed: English only ever stands for the engine's state.
        let entry = menu.toldEntry ?? InputModes.engineMode(for: .mixed)
        menu.toldEntry = entry
        self.menu = menu
        let session = engine?.makeSession(mode: entry)
        self.engine = session
        self.reportedMode = .mixed
        self.display = display
        self.keyPoster = keyPoster
        self.clock = clock
        self.schedule = schedule
        if let reply = session?.state() {
            // A new session has nothing being typed, so only the state is read.
            _ = noteState(reply)
        }
    }

    public var isAvailable: Bool { engine != nil }

    // MARK: Events

    /// Returns true when the key was used and must not reach the app.
    public func handle(_ event: RawKeyEvent, client: TextClient) -> Bool {
        if let pending = pendingDelete {
            if event.kind == .keyDown, event.keyCode == KeyTranslator.KeyCode.backspace {
                // One of the Backspace keys this session sent: let the app have it.
                if pending.remaining > 1 {
                    pendingDelete?.remaining -= 1
                } else {
                    pendingDelete = nil
                    pending.cancelTimeout()
                    // The app removes the character after this call returns.
                    _ = schedule(0) { [weak self] in
                        self?.carryOut(pending.rest, on: pending.client)
                    }
                }
                return false
            }
            finishPendingDelete()
        }

        let time = event.timeMs ?? clock()
        guard let input = translator.translate(event, at: time) else {
            // A modifier event for a key the shell does not know.
            return false
        }
        guard let engine else { return false }
        // The engine hears of this key; a wake it asked for is moot.
        stopWake()

        if !input.isModifier && !input.togglesChinese { clearConversion() }
        if input.togglesChinese && event.isRepeat { return lastConversion != nil }
        let context = readContext(client)
        justCommitted = false
        let reply = replyForTesting?(input)
            ?? engine.key(input, timeMs: time, beforeCaret: context?.engineText)
        // Releasing Control while its contextual menu is tracking can
        // send another flags event. Redrawing would invalidate the action.
        let controlEvent = input.isModifier && (event.keyCode == KeyTranslator.KeyCode.leftControl
            || event.keyCode == KeyTranslator.KeyCode.rightControl)
        carryOut(reply, on: client, previousCaret: context?.location, keepMenuIfUnchanged: controlEvent && hasMarkedText
            && reply.preedit == shownPreedit && reply.commit == nil && reply.deleteBefore == 0)
        scheduleWake(reply, client: client)
        if reply.wakeMs != nil { Log.note("Shift let go alone: waiting for a late key") }
        onActivity?()

        // Let the engine see the chord first, so releasing Shift cannot
        // switch modes. Only completed text can be converted.
        if input.togglesChinese, !reply.handled, reply.commit == nil, reply.deleteBefore == 0 {
            return toggleChinese(client: client)
        }
        // Modifier keys and Command shortcuts always reach the app.
        if input.isModifier { return false }
        if input.hasCommand {
            forgetOwnText()
            return false
        }
        if !reply.handled { forgetOwnText() }
        return reply.handled
    }

    private func clearConversion() {
        cancelConversionExpiry?()
        cancelConversionExpiry = nil
        lastConversion = nil
    }

    @discardableResult
    func toggleChinese(client: TextClient) -> Bool {
        let previous = lastConversion
        clearConversion()
        guard let engine, !hasMarkedText, pendingDelete == nil, !caretIsImplausible,
              let edit = ChineseConversion.prepare(in: client, previous: previous, convert: engine.engine.toggleChinese),
              edit.apply(to: client) else { return false }
        stopWake()
        // Clear the old caret context and any undo/spacing from the previous
        // word. This edit must not change the dictionary or any learned ranking.
        _ = engine.finish(timeMs: clock())
        shownList = nil
        postalAnchor = nil
        display.hide()
        forgetOwnText()
        lastConversion = edit
        cancelConversionExpiry = schedule(30) { [weak self] in
            self?.lastConversion = nil
            self?.cancelConversionExpiry = nil
        }
        return true
    }

    /// The user clicked a candidate.
    public func choose(index: Int, client: TextClient) {
        guard let engine else { return }
        stopWake()
        finishPendingDelete()
        let context = readContext(client)
        justCommitted = false
        let reply = engine.choose(index: index, timeMs: clock(), beforeCaret: context?.engineText)
        carryOut(reply, on: client)
        onActivity?()
    }

    /// A context-menu change refreshes the marked text and candidates in place.
    @discardableResult
    func setPreference(index: Int, action: PreferenceAction, client: TextClient) -> Bool {
        guard hasMarkedText, pendingDelete == nil,
              let reply = engine?.setPreference(index: index, action: action) else { return false }
        stopWake()
        carryOut(reply, on: client)
        onActivity?()
        return true
    }

    /// The field lost focus or the app asks to finish the text being typed.
    public func finish(client: TextClient) {
        clearConversion()
        stopWake()
        // A modifier pressed in this field may be released in another app.
        translator = KeyTranslator()
        finishPendingDelete()
        if let engine {
            // No mode request here: the field may be losing focus because the user
            // is switching to another input method, and asking the system for one
            // of hoho type's entries now would pull them back. No status badge
            // either: the user is leaving.
            carryOut(
                engine.finish(timeMs: clock()), on: client, mayRequestMode: false,
                announce: .never)
        }
        shownList = nil
        postalAnchor = nil
        display.hide()
        forgetOwnText()
    }

    /// The field got focus. `systemModeIdentifier` is the entry of hoho type now
    /// selected in the input menu, nil when the system says none is.
    ///
    /// A field may regain focus during a system mode switch. Apply the
    /// same indicator policy here as when processing the original key.
    public func activate(client: TextClient, systemModeIdentifier: String?) {
        clearConversion()
        stopWake()
        forgetOwnText()
        caretIsImplausible = false
        guard let systemModeIdentifier, engine != nil else { return }
        let previousMode = reportedMode
        let changed = catchUp(client: client)
        let announced = systemSelectedMode(systemModeIdentifier, client: client)
        syncModeIcon(client: client)
        if !announced, changed || reportedMode != .mixed || state?.only != nil {
            showStatus(client: client, previousMode: previousMode)
        }
    }

    /// Asks the engine for the state as it is now (a NULL event): another field
    /// may have changed the way of typing, and then any text this field still
    /// had comes as "commit". True when mode, the one reading or punctuation changed.
    private func catchUp(client: TextClient) -> Bool {
        guard let engine, pendingDelete == nil else { return false }
        let before = state
        carryOut(engine.state(), on: client, mayRequestMode: false, announce: .never)
        return state?.badgeChanged(from: before) ?? false
    }

    /// The system tells which entry of the input menu is selected. It does so
    /// when the user picks one, when this session asked for one, and again each
    /// time a field gets focus. Returns true for a user selection that
    /// has already handled its own status announcement.
    @discardableResult
    public func systemSelectedMode(_ identifier: String, client: TextClient) -> Bool {
        guard let mode = InputModes.mode(forIdentifier: identifier) else { return false }
        // Compare with the engine's mode as it is, not as this field last heard.
        _ = catchUp(client: client)
        let previous = menu.systemIdentifier
        menu.systemIdentifier = identifier
        dropExpiredRequests()

        if let index = menu.pendingRequests.firstIndex(where: { $0.identifier == identifier }) {
            // The system doing what the shell asked. A late echo of an older
            // request leaves the system showing a mode the engine has left;
            // syncing asks once for the right one, and that request's own echo
            // ends it, so the two never chase each other.
            menu.pendingRequests.removeFirst(index + 1)
            syncModeIcon(client: client)
            return false
        }
        guard identifier != previous else { return false }

        menu.pendingRequests.removeAll()
        menu.lastAsked = nil
        guard let engine, mode != .english else {
            // The English entry is not in the input menu; only the shell selects
            // it, as a picture of the engine's state. Put the icon right.
            syncModeIcon(client: client)
            return false
        }
        // The user picked another entry in the input menu. Told to the engine
        // even when it already types that way, so the entry is the one it keeps.
        setMode(mode, engine: engine, client: client)
        return true
    }

    /// The user picked mixed or English in hoho type's own menu.
    /// Mixed while one reading only is in use goes back to every reading.
    public func chooseMode(_ mode: EngineReply.Mode, client: TextClient) {
        guard let engine, mode != reportedMode || (mode == .mixed && state?.only != nil) else { return }
        setMode(mode, engine: engine, client: client)
    }

    /// Tells the engine the user's choice; the answer's mode makes the shell
    /// ask the system for the matching entry (the icon).
    private func setMode(_ mode: EngineReply.Mode, engine: EngineSession, client: TextClient) {
        stopWake()
        finishPendingDelete()
        let entry = InputModes.engineMode(for: mode)
        menu.toldEntry = entry
        carryOut(engine.setMode(entry, timeMs: clock()), on: client, announce: .always)
        forgetOwnText()
    }

    /// True while punctuation is typed full width.
    public var fullWidthPunctuation: Bool { state?.punctuation == .full }

    /// Punctuation width can be chosen: in English typing it is always half.
    public var canChoosePunctuation: Bool { engine != nil && reportedMode != .english }

    /// The user picked full-width punctuation on or off in hoho type's menu. It
    /// is the engine's `punctuation` setting.
    public func setFullWidthPunctuation(_ full: Bool, client: TextClient) {
        guard let engine, canChoosePunctuation else { return }
        if !engine.engine.setSettings(["punctuation": full ? "full" : "half", "auto_punctuation": false]) {
            Log.error("engine did not take the punctuation setting")
        }
        carryOut(engine.state(), on: client, announce: .always)
    }

    // MARK: Waking the engine

    /// The engine asked to be called again after a while with no key (a Shift
    /// key let go alone switches then, unless the app passes on a key typed
    /// with it late).
    private func scheduleWake(_ reply: EngineReply, client: TextClient) {
        guard let wakeMs = reply.wakeMs else { return }
        cancelWake = schedule(TimeInterval(wakeMs) / 1000) { [weak self] in
            self?.wake(client: client)
        }
    }

    private func stopWake() {
        cancelWake?()
        cancelWake = nil
    }

    private func wake(client: TextClient) {
        cancelWake = nil
        guard let engine, pendingDelete == nil else { return }
        let context = readContext(client)
        justCommitted = false
        let before = reportedMode
        let reply = engine.wake(timeMs: clock(), beforeCaret: context?.engineText)
        carryOut(reply, on: client)
        if reportedMode != before {
            Log.note("Shift alone switched the way of typing")
        } else {
            Log.note("Shift alone switched nothing")
        }
        scheduleWake(reply, client: client)
        onActivity?()
    }

    // MARK: Carrying out an answer

    private func readContext(_ client: TextClient) -> CaretContext? {
        // An app caught answering a caret it does not have is not asked again
        // until the field gets focus anew; the engine is told nothing (NULL)
        // rather than "start of the document" on every key.
        guard !caretIsImplausible else { return nil }
        let markedCaretOffset = hasMarkedText
            ? shownPreedit.map { PreeditText.selectionRange(for: $0).location } ?? 0
            : nil
        return CaretContext.read(
            from: client, markedCaretOffset: markedCaretOffset, afterOwnCommit: justCommitted,
            implausible: &caretIsImplausible)
    }

    private func forgetOwnText() {
        ownTail = ""
        justCommitted = false
    }

    private func noteCommit(_ text: String) {
        ownTail = ScalarMath.suffix(ownTail + text, scalars: 64)
        justCommitted = true
        hasMarkedText = false
        shownPreedit = nil
    }

    /// In the order the engine's header gives: delete, commit, preedit, candidates, mode.
    private func carryOut(
        _ reply: EngineReply, on client: TextClient, mayRequestMode: Bool = true,
        announce: Announce = .ifChanged, previousCaret: Int? = nil, keepMenuIfUnchanged: Bool = false
    ) {
        var commit = reply.commit
        var preeditDone = false

        let previousPostal = postalAnchor
        if reply.preedit == nil, !reply.candidates.isEmpty, let code = reply.input {
            if let digit = reply.commit, let previousCaret, digit.utf16.count == 1 {
                postalAnchor = (code, previousCaret + 1)
            }
        } else {
            postalAnchor = nil
        }
        if let anchor = previousPostal, reply.deleteBefore > 0 {
            // Never post Backspace events or append an address when the
            // insertion point changed after the engine verified its context.
            shownList = nil
            display.hide()
            let n = anchor.code.utf16.count
            // IMK normalises an absent marked range to {NSNotFound, NSNotFound}.
            // Its length is meaningful only when the location exists.
            let marked = client.markedRange()
            guard let text = commit, !hasMarkedText, n == reply.deleteBefore, anchor.end >= n,
                  marked.location == NSNotFound || marked.length == 0 else { return }
            let range = NSRange(location: anchor.end - n, length: n)
            guard client.string(in: range) == anchor.code,
                  client.selectedRange() == NSRange(location: anchor.end, length: 0) else { return }
            client.insertText(text, replacementRange: range)
            forgetOwnText()
            noteCommit(text)
            return
        }
        if reply.deleteBefore > 0 {
            // The caret is read here, after any marked text is gone, never the
            // one read before the key: a range read while marked text showed,
            // or used while it shows, can be off, since Chrome and Electron
            // apps remove marked text after the call returns. The engine asks
            // to delete only when nothing is being typed (the space after an
            // English word goes in the same answer that starts the text being
            // typed); if marked text was showing all the same, the text read
            // now must still end with what this session inserted, or the plan
            // uses no range.
            clearMarkedText(on: client)
            let context = readContext(client)
            // A key the app gets right after this call cannot wait for sent
            // Backspace keys: the app would take it first.
            let plan = DeleteBefore.plan(
                scalars: reply.deleteBefore, context: context, ownTail: ownTail,
                appIdentifier: appIdentifier, canPostKeys: keyPoster.canPost && reply.handled)
            let tailBefore = ownTail
            ownTail = ScalarMath.droppingLast(ownTail, scalars: reply.deleteBefore)
            justCommitted = false

            switch plan {
            case .replace(let range):
                if let text = commit {
                    client.insertText(text, replacementRange: range)
                    noteCommit(text)
                    commit = nil
                } else if let preedit = reply.preedit {
                    // The app replaces the characters with the text being typed in one step.
                    showPreedit(preedit, on: client, replacing: range)
                    preeditDone = true
                } else {
                    client.insertText("", replacementRange: range)
                }
            case .backspaces(let count):
                // The rest waits until the app has taken the Backspace keys.
                var rest = reply
                rest.deleteBefore = 0
                let cancel = schedule(Self.backspaceTimeout) { [weak self] in
                    self?.finishPendingDelete()
                }
                pendingDelete = PendingDelete(
                    remaining: count, rest: rest, client: client, cancelTimeout: cancel)
                shownList = nil
                display.hide()
                keyPoster.postBackspaces(count)
                return
            case .skip:
                // The characters stay.
                ownTail = tailBefore
                Log.event("delete_before not carried out: caret unknown and keys cannot be sent")
            }
        }

        if let text = commit {
            // Inserting replaces the text being typed, if any.
            client.insertText(text, replacementRange: notFoundRange)
            noteCommit(text)
        }

        if !preeditDone {
            if let preedit = reply.preedit {
                if !(hasMarkedText && preedit == shownPreedit) {
                    showPreedit(preedit, on: client, replacing: notFoundRange)
                }
            } else {
                clearMarkedText(on: client)
            }
        }

        if reply.candidates.isEmpty {
            shownList = nil
            display.hide()
        } else {
            let list = CandidateList(
                items: reply.candidates, highlighted: reply.highlighted,
                page: reply.page, pageCount: reply.pageCount, input: reply.input)
            if !keepMenuIfUnchanged || list != shownList {
                shownList = list
                let anchor = reply.preedit.map(PreeditText.anchorIndex) ?? 0
                display.show(list, near: client.caretRect(markedIndex: anchor))
            }
        }

        let previousMode = reportedMode
        let changed = noteState(reply)
        if mayRequestMode {
            syncModeIcon(client: client)
        }
        if announce == .always || (announce == .ifChanged && changed) {
            showStatus(client: client, previousMode: previousMode)
        }
    }

    /// Takes mode, the one reading and punctuation from an answer. True when
    /// any differs from the answer before.
    private func noteState(_ reply: EngineReply) -> Bool {
        // An answer with a mode tells the one reading too: none when absent.
        let only = reply.mode != nil ? reply.only : state?.only
        if let mode = reply.mode {
            reportedMode = mode
        }
        let new = TypingState(
            mode: reportedMode, punctuation: reply.punctuation ?? state?.punctuation ?? .half,
            only: only, autoPunctuation: reply.punctuation != nil
                ? reply.autoPunctuation : (state?.autoPunctuation ?? false))
        let changed = new.badgeChanged(from: state)
        state = new
        return changed
    }

    private func showStatus(client: TextClient, previousMode: EngineReply.Mode) {
        guard let status, let state else { return }
        // The system already identifies English and mixed typing on a
        // source switch. Clear any lingering badge, including on re-entry.
        // Changes within mixed typing (reading, punctuation) are ours.
        if client.showsInputSourceIndicator && (state.mode != previousMode || state.mode == .english) {
            status.hide()
            return
        }
        let anchor = (hasMarkedText ? shownPreedit.map(PreeditText.anchorIndex) : nil) ?? 0
        status.show(state, near: client.caretRect(markedIndex: anchor))
    }

    private func showPreedit(_ preedit: EngineReply.Preedit, on client: TextClient, replacing range: NSRange) {
        client.setMarkedText(
            PreeditText.attributedString(for: preedit),
            selectionRange: PreeditText.selectionRange(for: preedit),
            replacementRange: range)
        hasMarkedText = true
        shownPreedit = preedit
    }

    private func clearMarkedText(on client: TextClient) {
        guard hasMarkedText else { return }
        client.setMarkedText(
            NSAttributedString(), selectionRange: NSRange(location: 0, length: 0),
            replacementRange: notFoundRange)
        hasMarkedText = false
        shownPreedit = nil
    }

    /// Stops waiting for sent Backspace keys and carries out the rest of the answer.
    private func finishPendingDelete() {
        guard let pending = pendingDelete else { return }
        pendingDelete = nil
        pending.cancelTimeout()
        carryOut(pending.rest, on: pending.client)
    }

    /// Makes the menu bar icon show the mode the engine reports, by asking the
    /// system to select that entry of hoho type. Asked once per change.
    private func syncModeIcon(client: TextClient) {
        guard engine != nil else { return }
        let wanted = InputModes.identifier(for: reportedMode)
        if wanted == menu.systemIdentifier {
            menu.lastAsked = nil
            return
        }
        guard menu.lastAsked != wanted else { return }
        menu.lastAsked = wanted
        // Noted before asking: the system may answer during the call.
        menu.pendingRequests.append((wanted, clock()))
        client.selectInputMode(wanted)
    }

    private func dropExpiredRequests() {
        let now = clock()
        menu.pendingRequests.removeAll { now > $0.time && now - $0.time > Self.requestEchoTimeoutMs }
    }
}
