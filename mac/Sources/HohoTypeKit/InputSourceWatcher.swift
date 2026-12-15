import Carbon
import Foundation

/// What `InputSourceWatcher` asks of the system; tests put a stand-in here.
protocol InputSourceSystem {
    /// The identifier of the input source selected now.
    var currentIdentifier: String? { get }
    /// True when the input source selected now is a plain keyboard layout (ABC).
    var currentIsKeyboardLayout: Bool { get }
    /// True while a password field has secure event input on.
    var secureInputIsOn: Bool { get }
    /// Selects an input source of the input menu; false when it could not.
    func select(_ identifier: String) -> Bool
}

struct SystemInputSources: InputSourceSystem {
    var currentIdentifier: String? { InputSources.currentIdentifier() }
    var currentIsKeyboardLayout: Bool { InputSources.currentIsKeyboardLayout() }
    var secureInputIsOn: Bool { IsSecureEventInputEnabled() }
    func select(_ identifier: String) -> Bool { InputSources.select(identifier: identifier) }
}

/// Watches which input source is selected, for two things the system leaves
/// undone:
///
/// - Another program selects another input source (`TISSelectInputSource`; on
///   macOS 26 also the system's own switching by window). The system then does
///   not deactivate the field, so the text being typed and the candidate window
///   would stay. `onLeft` is called, and the field is finished as when it loses
///   focus.
/// - The lock screen selects a keyboard layout (ABC) and, after unlocking, the
///   system does not select hoho type again. The watcher remembers the input
///   source the user last selected, not counting changes while the screen is
///   locked or the first switch to a keyboard layout right after secure input
///   turned on (a password field), and selects it again after unlocking if the
///   system left a keyboard layout selected, unless a password field has focus.
///
/// Used from the main thread only.
final class InputSourceWatcher: NSObject {
    /// After unlocking the system switches a few more times; wait for them.
    static let unlockDelay: TimeInterval = 1
    /// When a password field has focus at that moment, try once more after this.
    static let secureRetryDelay: TimeInterval = 1

    private let system: InputSourceSystem
    private let schedule: (TimeInterval, @escaping () -> Void) -> (() -> Void)
    /// Called when an input source that is not hoho type's was selected.
    var onLeft: () -> Void = {}
    /// The input source the user last selected.
    private(set) var lastChosen: String?
    private var locked = false
    private var started = false
    /// Whether secure input was on at the last look. Secure input can stay on
    /// for good (Terminal's Secure Keyboard Entry), and then the user's own
    /// switches must still count.
    private var secureWasOn: Bool
    private var cancelUnlock: (() -> Void)?

    init(system: InputSourceSystem, schedule: @escaping (TimeInterval, @escaping () -> Void) -> (() -> Void)) {
        self.system = system
        self.schedule = schedule
        lastChosen = system.currentIdentifier
        secureWasOn = system.secureInputIsOn
    }

    static func isHohoType(_ identifier: String) -> Bool {
        identifier.hasPrefix(InputModes.bundleIdentifier)
    }

    /// Listens for the system's notifications. The input method is a background
    /// process, which gets no distributed notifications while suspended unless
    /// it asks for them at once.
    func start() {
        guard !started else { return }
        started = true
        let center = DistributedNotificationCenter.default()
        let observe: [(String, Selector)] = [
            (kTISNotifySelectedKeyboardInputSourceChanged as String, #selector(sourceChangedNotification)),
            ("com.apple.screenIsLocked", #selector(screenLockedNotification)),
            ("com.apple.screenIsUnlocked", #selector(screenUnlockedNotification)),
        ]
        for (name, selector) in observe {
            center.addObserver(
                self, selector: selector, name: Notification.Name(name), object: nil,
                suspensionBehavior: .deliverImmediately)
        }
    }

    @objc private func sourceChangedNotification(_: Notification) {
        DispatchQueue.main.async { self.sourceChanged() }
    }

    @objc private func screenLockedNotification(_: Notification) {
        DispatchQueue.main.async { self.screenLocked() }
    }

    @objc private func screenUnlockedNotification(_: Notification) {
        DispatchQueue.main.async { self.screenUnlocked() }
    }

    func sourceChanged() {
        guard let current = system.currentIdentifier else { return }
        let secureIsOn = system.secureInputIsOn
        // Secure input has just turned on and the system switched to a keyboard
        // layout: that is the password field's switch, not the user's.
        let passwordFieldSwitch = secureIsOn && !secureWasOn && system.currentIsKeyboardLayout
        secureWasOn = secureIsOn
        if !locked && !passwordFieldSwitch {
            lastChosen = current
        }
        if !Self.isHohoType(current) {
            Log.event("another input source was selected")
            onLeft()
        }
    }

    func screenLocked() {
        cancelUnlock?()
        cancelUnlock = nil
        locked = true
    }

    func screenUnlocked() {
        cancelUnlock?()
        cancelUnlock = schedule(Self.unlockDelay) { [weak self] in
            self?.cancelUnlock = nil
            self?.locked = false
            self?.selectAgainAfterUnlocking(retry: true)
        }
    }

    private func selectAgainAfterUnlocking(retry: Bool) {
        secureWasOn = system.secureInputIsOn
        guard let lastChosen, Self.isHohoType(lastChosen),
              let current = system.currentIdentifier, !Self.isHohoType(current),
              system.currentIsKeyboardLayout
        else { return }
        if system.secureInputIsOn {
            // A password field has focus; ABC is right there. Look once more.
            if retry {
                cancelUnlock = schedule(Self.secureRetryDelay) { [weak self] in
                    self?.cancelUnlock = nil
                    self?.selectAgainAfterUnlocking(retry: false)
                }
            }
            return
        }
        // The English entry is the picture of the engine's state; if it cannot be
        // selected, the Chinese one can, and the shell puts the icon right.
        if system.select(lastChosen) || (lastChosen != InputModes.mixed && system.select(InputModes.mixed)) {
            Log.event("selected hoho type again after unlocking")
        } else {
            Log.error("could not select hoho type again after unlocking")
        }
    }
}
