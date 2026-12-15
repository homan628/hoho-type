import AppKit

/// The candidate window: a panel that never takes focus and shows on every
/// Space and over full-screen apps. One for the whole process.
public final class CandidatePanel: CandidateDisplay {
    private var panel: NSPanel?
    let view = CandidateView()
    private var lastCaret: NSRect?
    private var shownCaret: NSRect?
    /// Called with the index of the candidate the user clicked.
    public var onChoose: ((Int) -> Void)?
    /// Customize the visible candidate without selecting it.
    var onPreference: ((Int, PreferenceAction) -> Bool)?
    /// Called after the window is shown, moved or hidden.
    public var onChange: (() -> Void)?

    /// The window's frame while it is on screen.
    public var visibleFrame: NSRect? {
        guard let panel, panel.isVisible else { return nil }
        return panel.frame
    }

    public init(appearance: AppearanceModel? = nil) {
        view.onChoose = { [weak self] index in self?.onChoose?(index) }
        view.onPreference = { [weak self] index, action in
            guard let self, self.visibleFrame != nil else { return }
            guard self.onPreference?(index, action) == true else {
                // Remain nonactivating: a modal alert would finish composition.
                var list = self.view.list
                list.input = Strings.text("candidate.action.error", "無法更新候選，請重新選擇。")
                self.show(list, near: self.shownCaret)
                return
            }
        }
        if let appearance {
            view.settings = appearance.settings
            appearance.observe { [weak self] settings in self?.apply(settings) }
        }
        // The system's accent colour can be the window's colour.
        NotificationCenter.default.addObserver(
            forName: NSColor.systemColorsDidChangeNotification, object: nil, queue: .main
        ) { [weak self] _ in
            self?.view.needsDisplay = true
        }
    }

    /// New settings show at once, also on a window already on screen.
    func apply(_ settings: AppearanceSettings) {
        view.settings = settings
        guard let panel, panel.isVisible else { return }
        show(view.list, near: shownCaret)
    }

    func makePanel() -> NSPanel {
        let panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 100, height: 100),
            styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        panel.hidesOnDeactivate = false
        panel.becomesKeyOnlyIfNeeded = true
        // Above menus, pop-ups and full-screen apps. (`isFloatingPanel` would put
        // the level back to floating, so it is not set.)
        panel.level = NSWindow.Level(rawValue: Int(CGShieldingWindowLevel()) - 1)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        // The system's window shadow stands for the card's shadow.
        panel.hasShadow = true
        panel.isReleasedWhenClosed = false
        panel.animationBehavior = .none
        panel.contentView = view
        return panel
    }

    public func show(_ list: CandidateList, near caret: NSRect?) {
        let panel = self.panel ?? makePanel()
        self.panel = panel

        if let caret { lastCaret = caret }
        shownCaret = caret
        // An app that does not tell where its caret is: stay where the window
        // last was, or go to the pointer the first time.
        let anchor = caret ?? lastCaret
            ?? NSRect(origin: NSEvent.mouseLocation, size: .zero)

        let screens = NSScreen.screens
        var visible = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        if let index = PanelPlacement.screenIndex(for: anchor, frames: screens.map(\.frame)) {
            visible = screens[index].visibleFrame
        }
        view.metrics.lineMaximumWidth = visible.width
        let size = view.update(list)
        let origin = PanelPlacement.origin(caret: anchor, panel: size, screen: visible)
        panel.setFrame(NSRect(origin: origin, size: size), display: true)
        panel.invalidateShadow()
        panel.orderFrontRegardless()
        onChange?()
    }

    public func hide() {
        view.invalidateMenu()
        guard let panel, panel.isVisible else { return }
        panel.orderOut(nil)
        onChange?()
    }
}
