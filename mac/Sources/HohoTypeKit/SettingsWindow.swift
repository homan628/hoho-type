import AppKit
import SwiftUI

/// The settings window: one per process, opened from the input menu or with
/// `HohoType --settings`. The input method has no Dock icon, so opening it
/// activates the process; closing it gives the keyboard back to the app that
/// had it.
public final class SettingsWindowController: NSObject, NSWindowDelegate {
    public static let shared = SettingsWindowController()

    /// Posted by `HohoType --settings` for the running input method to open its window.
    public static let openRequest = Notification.Name("org.hohotype.inputmethod.HohoType.openSettings")
    /// The running input method's answer to `openRequest`.
    public static let openedReply = Notification.Name("org.hohotype.inputmethod.HohoType.settingsOpened")

    public static let defaultSize = CGSize(width: 720, height: 860)

    private var window: NSWindow?
    private var typing: TypingSettingsModel?
    private var previousApp: NSRunningApplication?
    /// Renames the window when the language changes.
    private var titleObserver: Int?
    /// Called after the window closed (the standalone process quits then).
    var onClose: (() -> Void)?

    /// The notifications this controller answers; tests use names of their own.
    let requestName: Notification.Name
    let replyName: Notification.Name
    /// What a request from another process does: the window, except in tests.
    var onOpenRequest: (() -> Void)?

    init(requestName: Notification.Name = openRequest, replyName: Notification.Name = openedReply) {
        self.requestName = requestName
        self.replyName = replyName
        super.init()
    }

    public var isOpen: Bool { window != nil }

    /// The window's content view; the preview tool draws it offscreen.
    public static func makeContentView(
        appearance: AppearanceModel, typing: TypingSettingsModel, about: AboutInfo = .bundled,
        section: SettingsSection = .appearance, showShortcuts: Bool = false
    ) -> NSView {
        NSHostingView(rootView: SettingsRootView(
            appearance: appearance, typing: typing, about: about, section: section,
            showShortcuts: showShortcuts))
    }

    public static func makeWindow(content: NSView, size: CGSize = defaultSize) -> NSWindow {
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: size),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: true)
        window.title = Strings.text("settings.window", "HoHo Type 設定")
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.isMovableByWindowBackground = true
        window.isReleasedWhenClosed = false
        window.collectionBehavior = [.moveToActiveSpace, .fullScreenAuxiliary]
        window.minSize = CGSize(width: 640, height: 560)
        window.contentView = content
        return window
    }

    /// Brings the window to the front, making it first if needed.
    public func show() {
        if AppContext.shared.welcome?.bringForwardIfOpen() == true { return }
        let window = self.window ?? makeLiveWindow()
        self.window = window
        typing?.reload()
        let front = NSWorkspace.shared.frontmostApplication
        if let front, front.processIdentifier != getpid() { previousApp = front }
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        window.orderFrontRegardless()
    }

    private func makeLiveWindow() -> NSWindow {
        let context = AppContext.shared
        let typing = TypingSettingsModel { AppContext.shared.engine }
        self.typing = typing
        let window = Self.makeWindow(
            content: Self.makeContentView(appearance: context.appearance, typing: typing))
        // Fits a small screen; the settings scroll under the preview.
        if let screen = NSScreen.main?.visibleFrame {
            var frame = window.frame
            frame.size.height = min(frame.height, screen.height - 40)
            window.setFrame(frame, display: false)
        }
        window.center()
        window.delegate = self
        titleObserver = context.appearance.observe { [weak window] _ in
            window?.title = Strings.text("settings.window", "HoHo Type 設定")
        }
        return window
    }

    public func windowDidBecomeKey(_ notification: Notification) {
        // Control+. or the input menu may have changed punctuation meanwhile.
        typing?.reload()
    }

    public func windowWillClose(_ notification: Notification) {
        window?.delegate = nil
        window = nil
        typing = nil
        if let titleObserver { AppContext.shared.appearance.removeObserver(titleObserver) }
        titleObserver = nil
        if let previousApp, !previousApp.isTerminated {
            if #available(macOS 14.0, *) { NSApp.yieldActivation(to: previousApp) }
            previousApp.activate(options: [])
        }
        previousApp = nil
        onClose?()
    }

    // MARK: Opening from another process

    /// The running input method opens its window when `HohoType --settings` asks.
    public func listenForOpenRequests() {
        DistributedNotificationCenter.default().addObserver(
            self, selector: #selector(openRequested(_:)), name: requestName, object: nil,
            suspensionBehavior: .deliverImmediately)
    }

    func stopListening() {
        DistributedNotificationCenter.default().removeObserver(self, name: requestName, object: nil)
    }

    @objc private func openRequested(_ notification: Notification) {
        if let onOpenRequest { onOpenRequest() } else { show() }
        DistributedNotificationCenter.default().postNotificationName(
            replyName, object: nil, userInfo: nil, deliverImmediately: true)
    }

    /// Asks the running input method to open its window; true when it answered in time.
    static func askRunningInstance(
        request: Notification.Name = openRequest, reply: Notification.Name = openedReply,
        timeout: TimeInterval = 2
    ) -> Bool {
        var answered = false
        let center = DistributedNotificationCenter.default()
        let observer = center.addObserver(forName: reply, object: nil, queue: .main) { _ in
            answered = true
        }
        defer { center.removeObserver(observer) }
        center.postNotificationName(request, object: nil, userInfo: nil, deliverImmediately: true)
        let deadline = Date().addingTimeInterval(timeout)
        while !answered, Date() < deadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.02))
        }
        return answered
    }

    /// `HohoType --settings`: asks the running input method to open its window;
    /// with none running, opens the window in this process and quits when it closes.
    public static func runFromCommandLine() -> Never {
        let others = NSRunningApplication.runningApplications(withBundleIdentifier: InputModes.bundleIdentifier)
            .filter { $0.processIdentifier != getpid() }
        if !others.isEmpty {
            if askRunningInstance() {
                print("the running HoHo Type opened its settings window")
                exit(0)
            }
            print("HoHo Type is running but did not answer (an older build?); restart it and try again")
            exit(1)
        }

        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let context = AppContext.shared
        let welcome = WelcomeGate(defaults: .standard)
        welcome.prepare(existing: welcome.hasProfile(at: URL(fileURLWithPath: AppContext.userFolder)))
        context.openEngineIfNeeded()
        let controller = shared
        controller.listenForOpenRequests()
        controller.onClose = {
            context.flushNow()
            exit(0)
        }
        DispatchQueue.main.async { controller.show() }
        app.run()
        exit(0)
    }
}
