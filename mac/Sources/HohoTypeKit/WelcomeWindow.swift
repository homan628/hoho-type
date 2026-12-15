import AppKit
import Carbon
import SwiftUI

/// Capture this once, before startup can create settings.json for the time zone.
/// Registration, tests and the preview tool never start this flow.
struct WelcomeGate {
    private static let key = "welcome.status"
    let defaults: UserDefaults
    var pending: Bool { defaults.string(forKey: Self.key) == "pending" }

    func hasProfile(at folder: URL) -> Bool {
        AppearanceSettings.Key.all.contains { defaults.object(forKey: $0) != nil }
            || ["settings.json", "learning.tsv", "learning.log", "preferences.json", "snippets.json"]
            .contains { FileManager.default.fileExists(atPath: folder.appendingPathComponent($0).path) }
    }

    func prepare(existing: @autoclosure () -> Bool) {
        if defaults.object(forKey: Self.key) == nil {
            defaults.set(existing() ? "done" : "pending", forKey: Self.key)
        }
    }

    func finish() { defaults.set("done", forKey: Self.key) }
}

extension WelcomePreferences {
    static func suggested(_ current: TypingSettings) -> Self {
        var draft = Self(current)
        draft.punctuation = "auto"
        draft.leftShift = "english"
        draft.rightShift = "english"
        return draft
    }
}

/// One welcome window for the whole IMK server. No UI until a client actually activates.
public final class WelcomeWindow: NSObject, NSWindowDelegate {
    public static let size = CGSize(width: 610, height: 584)
    private let gate: WelcomeGate
    private let allowed: (Engine) -> Bool
    private let present: ((Engine) -> Void)?
    private var window: NSWindow?
    private var previous: NSRunningApplication?
    private var request: DispatchWorkItem?

    init(defaults: UserDefaults = .standard,
         allowed: @escaping (Engine) -> Bool = { !$0.isStub && !IsSecureEventInputEnabled() },
         present: ((Engine) -> Void)? = nil) {
        self.gate = WelcomeGate(defaults: defaults)
        self.allowed = allowed
        self.present = present
        super.init()
    }

    func prepare() {
        gate.prepare(existing: gate.hasProfile(at: URL(fileURLWithPath: AppContext.userFolder)))
    }

    func cancelRequest() {
        request?.cancel()
        request = nil
    }

    func activated(_ controller: HohoInputController, appID: String?) {
        guard gate.pending, window == nil, appID != InputModes.bundleIdentifier else { return }
        cancelRequest()
        let frontPID = NSWorkspace.shared.frontmostApplication?.processIdentifier
        // Do not interrupt an in-flight key or a field which has already lost focus.
        let work = DispatchWorkItem { [weak self, weak controller] in
            guard let self, let controller, self.gate.pending, self.window == nil,
                  AppContext.shared.activeController === controller,
                  frontPID == NSWorkspace.shared.frontmostApplication?.processIdentifier,
                  AppContext.shared.currentSystemModeIdentifier() != nil,
                  let engine = AppContext.shared.engine, self.allowed(engine),
                  !SettingsWindowController.shared.isOpen else { return }
            self.request = nil
            (self.present ?? self.show)(engine)
        }
        request = work
        DispatchQueue.main.async(execute: work)
    }

    func bringForwardIfOpen() -> Bool {
        guard let window else { return false }
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        return true
    }

    private func show(engine: Engine) {
        let draft = WelcomePreferences.suggested(TypingSettings(engine: engine.settings()))
        let content = NSHostingView(rootView: WelcomeView(
            initial: draft, finish: { $0.save(to: engine) },
            dismiss: { [weak self] in self?.window?.close() }))
        content.sizingOptions = []
        let panel = NSWindow(contentRect: NSRect(origin: .zero, size: Self.size),
            styleMask: [.titled, .closable, .fullSizeContentView], backing: .buffered, defer: true)
        panel.title = Strings.text("welcome.setup", "打字方式設定")
        panel.titleVisibility = .hidden
        panel.titlebarAppearsTransparent = true
        panel.isReleasedWhenClosed = false
        panel.collectionBehavior = [.moveToActiveSpace, .fullScreenAuxiliary]
        panel.isMovableByWindowBackground = true
        panel.contentView = content
        if let visible = NSScreen.main?.visibleFrame, visible.height < Self.size.height + 24 {
            panel.setContentSize(CGSize(width: Self.size.width, height: visible.height - 24))
        }
        panel.center()
        panel.delegate = self
        previous = NSWorkspace.shared.frontmostApplication
        window = panel
        _ = bringForwardIfOpen()
    }

    public func windowWillClose(_ notification: Notification) {
        // Skip and the red close button keep the current values, just once.
        gate.finish()
        window?.delegate = nil
        window = nil
        if let previous, !previous.isTerminated, previous.processIdentifier != getpid(), NSApp.isActive {
            if #available(macOS 14.0, *) { NSApp.yieldActivation(to: previous) }
            previous.activate(options: [])
        }
        previous = nil
    }

    public static func preview(secondPage: Bool) -> NSView {
        let content = NSHostingView(rootView: WelcomeView(initial: .suggested(TypingSettings()),
            secondPage: secondPage, finish: { _ in true }, dismiss: {}))
        content.sizingOptions = []
        return content
    }
}
