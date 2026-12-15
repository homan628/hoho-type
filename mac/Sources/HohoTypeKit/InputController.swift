import AppKit
import Carbon
import InputMethodKit

/// The system makes one of these per app text input (per IMK client). It is
/// only an adapter: events go to the client's ClientSession, which asks the
/// engine and carries out the answer.
@objc(HohoInputController)
public final class HohoInputController: IMKInputController {
    private var session: ClientSession?

    private var context: AppContext { AppContext.shared }

    private func currentSession() -> ClientSession {
        // A session made while the engine could not be opened is replaced once it can.
        if let session, session.isAvailable || context.engine == nil {
            return session
        }
        let session = context.makeSession()
        self.session = session
        return session
    }

    private func textClient(_ sender: Any?) -> IMKTextClient? {
        let client = IMKTextClient(sender: sender) ?? IMKTextClient(sender: self.client())
        if client == nil { Log.error("client does not take text input") }
        return client
    }

    // MARK: Keys

    public override func recognizedEvents(_ sender: Any!) -> Int {
        Int(NSEvent.EventTypeMask.keyDown.rawValue | NSEvent.EventTypeMask.flagsChanged.rawValue)
    }

    public override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event, let raw = RawKeyEvent(event), let client = textClient(sender) else {
            return false
        }
        if context.activeController === self, event.type == .keyDown || event.modifierFlags.contains(.shift) {
            context.welcome?.cancelRequest()
        }
        return currentSession().handle(raw, client: client)
    }

    /// A click in the candidate window.
    func chooseCandidate(_ index: Int) {
        guard let client = textClient(self.client()) else { return }
        currentSession().choose(index: index, client: client)
    }

    func setPreference(index: Int, action: PreferenceAction) -> Bool {
        guard let sender = activeSender, context.activeController === self,
              let client = textClient(sender), let session else { return false }
        return session.setPreference(index: index, action: action, client: client)
    }

    // MARK: Focus

    /// The client `activateServer` was given, until the field is finished.
    private var activeSender: Any?

    public override func activateServer(_ sender: Any!) {
        activeSender = sender
        context.activeController = self
        context.openEngineIfNeeded()
        context.syncTimeZone()
        guard let client = textClient(sender) else { return }
        let session = currentSession()
        session.appIdentifier = client.bundleIdentifier
        session.activate(client: client, systemModeIdentifier: context.currentSystemModeIdentifier())
        context.welcome?.activated(self, appID: client.bundleIdentifier)
    }

    public override func deactivateServer(_ sender: Any!) {
        activeSender = nil
        if let client = textClient(sender) {
            session?.finish(client: client)
        }
        context.display.hide()
        // The next field may have been activated first and shown its own state.
        if context.activeController === self {
            context.welcome?.cancelRequest()
            context.status.hide()
        }
        context.flushNow()
    }

    /// Another program selected another input source while this field was
    /// active. The system does not deactivate the field then, so do as if it had.
    func otherInputSourceSelected() {
        guard let sender = activeSender else { return }
        Log.event("another input source was selected while a field was active")
        deactivateServer(sender)
    }

    /// The app asks to finish the text being typed (a click elsewhere, for example).
    public override func commitComposition(_ sender: Any!) {
        guard let client = textClient(sender) else { return }
        session?.finish(client: client)
    }

    public override func inputControllerWillClose() {
        session = nil
        if context.activeController === self {
            context.welcome?.cancelRequest()
            context.activeController = nil
            context.display.hide()
        }
        super.inputControllerWillClose()
    }

    // MARK: Input menu

    /// The system calls this when another entry of hoho type is selected in the
    /// input menu, and each time a field gets focus.
    public override func setValue(_ value: Any!, forTag tag: Int, client sender: Any!) {
        guard tag == kTextServiceInputModePropertyTag, let identifier = value as? String,
              let client = textClient(sender)
        else { return }
        currentSession().systemSelectedMode(identifier, client: client)
    }

    /// hoho type's lines in the input menu: Chinese and English (the
    /// current one ticked; picking one switches) and full-width punctuation
    /// (ticked while on; greyed out in English, which is always half width).
    /// When the engine is not working, only why; with the stand-in engine, a
    /// line saying so. Last, always, the settings window.
    public override func menu() -> NSMenu! {
        let menu = NSMenu()
        // Lines are enabled or not as set here, not by the responder chain.
        menu.autoenablesItems = false
        func note(_ line: String) {
            let item = NSMenuItem(title: line, action: nil, keyEquivalent: "")
            item.isEnabled = false
            menu.addItem(item)
        }
        func addSettings() {
            menu.addItem(.separator())
            menu.addItem(NSMenuItem(
                title: Self.localized("menu.settings", fallback: "設定…"),
                action: #selector(openSettings(_:)), keyEquivalent: ""))
        }
        guard let engine = context.engine else {
            let format = Self.localized("engine.unavailable", fallback: "引擎未能開啟：%@")
            note(String(format: format, context.engineError ?? "?"))
            note(Self.localized("engine.unavailable.effect", fallback: "現在只能直接打英文"))
            addSettings()
            return menu
        }

        let session = currentSession()
        let mode = session.reportedMode
        let lines: [(key: String, fallback: String, action: Selector, on: Bool, enabled: Bool)] = [
            ("menu.mode.mixed", "中文", #selector(selectMixedMode(_:)), mode == .mixed, true),
            ("menu.mode.english", "英文", #selector(selectEnglishMode(_:)), mode == .english, true),
            ("menu.punctuation.full", "全形標點", #selector(toggleFullWidthPunctuation(_:)),
             session.fullWidthPunctuation, session.canChoosePunctuation),
        ]
        for (index, line) in lines.enumerated() {
            if index == 2 { menu.addItem(.separator()) }
            let item = NSMenuItem(
                title: Self.localized(line.key, fallback: line.fallback),
                action: line.action, keyEquivalent: "")
            item.state = line.on ? .on : .off
            item.isEnabled = line.enabled
            menu.addItem(item)
        }
        let convert = NSMenuItem(
            title: Self.localized("menu.convertChinese", fallback: "繁簡轉換"),
            action: #selector(toggleChinese(_:)), keyEquivalent: "f")
        convert.keyEquivalentModifierMask = [.control, .shift]
        menu.addItem(convert)
        if engine.isStub {
            menu.addItem(.separator())
            note(Self.localized("engine.stub", fallback: "引擎：替身（測試用，不是真正的打法）"))
        }
        // Which build is running, and the ways to get the newest one: so the
        // user can tell a stale copy from a new one without a terminal.
        menu.addItem(.separator())
        note(String(format: Self.localized("menu.version", fallback: "版本 %@"), BuildInfo.description))
        if BuildInfo.sourceRoot != nil {
            menu.addItem(NSMenuItem(
                title: Self.localized("menu.redeploy", fallback: "重新部署（拉最新 main、build、安裝）…"),
                action: #selector(redeploy(_:)), keyEquivalent: ""))
        }
        menu.addItem(NSMenuItem(
            title: Self.localized("menu.restart", fallback: "重新啟動 HoHo Type"),
            action: #selector(restart(_:)), keyEquivalent: ""))
        addSettings()
        return menu
    }

    /// Opens Terminal on mac/scripts/redeploy.sh of the source this copy was
    /// built from (only a copy built on this Mac has that line).
    @objc func redeploy(_ sender: Any?) {
        context.redeploy()
    }

    /// Ends this process; the system starts the installed copy again.
    @objc func restart(_ sender: Any?) {
        context.restart()
    }

    /// The last line of the menu: the settings window.
    @objc func openSettings(_ sender: Any?) {
        context.openSettings()
    }

    /// InputMethodKit sends a menu line's action to the controller with a
    /// dictionary that holds the menu item and the client.
    private func menuClient(_ sender: Any?) -> IMKTextClient? {
        if let info = sender as? [AnyHashable: Any] {
            for value in info.values {
                if let client = IMKTextClient(sender: value) { return client }
            }
        }
        return textClient(sender)
    }

    @objc func selectMixedMode(_ sender: Any?) {
        guard let client = menuClient(sender) else { return }
        currentSession().chooseMode(.mixed, client: client)
    }

    @objc func selectEnglishMode(_ sender: Any?) {
        guard let client = menuClient(sender) else { return }
        currentSession().chooseMode(.english, client: client)
    }

    @objc func toggleChinese(_ sender: Any?) {
        guard context.activeController === self, activeSender != nil,
              let client = menuClient(sender) else { return }
        currentSession().toggleChinese(client: client)
    }

    @objc func toggleFullWidthPunctuation(_ sender: Any?) {
        guard let client = menuClient(sender) else { return }
        let session = currentSession()
        session.setFullWidthPunctuation(!session.fullWidthPunctuation, client: client)
    }

    private static func localized(_ key: String, fallback: String) -> String {
        Strings.text(key, fallback)
    }
}
