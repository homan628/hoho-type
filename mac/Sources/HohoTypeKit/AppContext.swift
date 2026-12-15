import AppKit
import Carbon
import InputMethodKit

/// What the whole input method process shares: the engine, the candidate
/// window and the connection to the system.
public final class AppContext {
    public static let shared = AppContext()

    public internal(set) var engine: Engine?
    /// Why the engine is not available, shown in the input menu.
    public internal(set) var engineError: String?
    /// The shell's appearance settings, shared by the windows that use them.
    public let appearance: AppearanceModel
    public let panel: CandidatePanel
    public let statusPanel: StatusPanel
    /// Where sessions show their candidates: the panel, except in tests.
    var display: CandidateDisplay
    /// Where sessions show the status badge: the status panel, except in tests.
    var status: StatusDisplay
    var keyPoster: KeyPoster = SystemKeyPoster()
    /// Opens the settings window; tests put a stand-in here.
    var openSettings: () -> Void = { SettingsWindowController.shared.show() }
    public weak var activeController: HohoInputController?

    var welcome: WelcomeWindow?
    private var server: IMKServer?
    private var lastOpenAttempt = Date.distantPast
    private var cancelFlush: (() -> Void)?
    private var signalSources: [DispatchSourceSignal] = []
    private var toldTimeZoneOffset: Int?

    /// Seconds without a key before learning is written to disk.
    private static let idleFlushDelay: TimeInterval = 15
    private static let openRetryInterval: TimeInterval = 10

    private init() {
        HohoFonts.registerBundled()
        appearance = AppearanceModel(store: AppearanceModel.defaultStore())
        Strings.use(appearance.settings.language)
        panel = CandidatePanel(appearance: appearance)
        statusPanel = StatusPanel(appearance: appearance)
        display = panel
        status = statusPanel
        watchTimeZone()
        panel.onChoose = { [weak self] index in
            self?.activeController?.chooseCandidate(index)
        }
        panel.view.codesForText = { [weak self] text in self?.engine?.codes(for: text) }
        panel.onPreference = { [weak self] index, action in
            self?.activeController?.setPreference(index: index, action: action) ?? false
        }
        statusPanel.candidateFrame = { [weak panel] in panel?.visibleFrame }
        panel.onChange = { [weak statusPanel] in statusPanel?.candidatesChanged() }
        appearance.observe { [weak self] settings in
            Strings.use(settings.language)
            self?.engine?.syncArrangement(settings.arrangement)
        }
    }

    public static var dictionaryFolder: String {
        (Bundle.main.resourcePath ?? Bundle.main.bundlePath) + "/dict"
    }

    /// `~/Library/Application Support/hoho type/`. The shell never removes or
    /// rewrites anything in it; the engine owns its contents.
    public static var userFolder: String {
        let support = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)
            .first ?? URL(fileURLWithPath: NSHomeDirectory() + "/Library/Application Support")
        return support.appendingPathComponent("hoho type", isDirectory: true).path
    }

    /// Starts the connection the system's apps talk to. Returns false when the
    /// bundle does not declare one (the binary was started outside its bundle).
    public func startServer() -> Bool {
        guard let name = Bundle.main.infoDictionary?["InputMethodConnectionName"] as? String,
              let identifier = Bundle.main.bundleIdentifier,
              let server = IMKServer(name: name, bundleIdentifier: identifier)
        else {
            Log.error("cannot start: no InputMethodConnectionName in the bundle")
            return false
        }
        self.server = server
        Log.event("server started")
        return true
    }

    /// Opens the engine if it is not open. After a failure it is tried again
    /// when a field gets focus, at most every few seconds, so installing the
    /// dictionaries later needs no restart.
    public func openEngineIfNeeded() {
        guard engine == nil, Date().timeIntervalSince(lastOpenAttempt) >= Self.openRetryInterval
        else { return }
        lastOpenAttempt = Date()
        let started = DispatchTime.now().uptimeNanoseconds
        do {
            let engine = try Engine(dictionaryFolder: Self.dictionaryFolder, userFolder: Self.userFolder)
            self.engine = engine
            engineError = nil
            Log.event(engine.isStub ? "engine opened (the stand-in, not the real engine)" : "engine opened")
            Log.timing(
                "engine open took",
                milliseconds: Double(DispatchTime.now().uptimeNanoseconds - started) / 1e6)
            syncTimeZone()
            engine.syncArrangement(appearance.settings.arrangement)
        } catch let error as EngineOpenError {
            engineError = error.message
            Log.error("engine did not open", detail: error.message)
        } catch {
            engineError = String(describing: error)
            Log.error("engine did not open")
        }
    }

    /// Tells the engine the user's time zone when it is not the one last told.
    /// Called at start, when the system says the zone changed, and when a field
    /// gets focus (which also catches summer time starting and ending).
    public func syncTimeZone() {
        let offset = TimeZone.current.secondsFromGMT() / 60
        guard let engine, offset != toldTimeZoneOffset else { return }
        engine.syncTimeZone(offsetMinutes: offset)
        toldTimeZoneOffset = offset
    }

    private func watchTimeZone() {
        NotificationCenter.default.addObserver(
            forName: .NSSystemTimeZoneDidChange, object: nil, queue: .main
        ) { [weak self] _ in
            self?.syncTimeZone()
        }
    }

    public func makeSession() -> ClientSession {
        let session = ClientSession(
            engine: engine, systemModeIdentifier: currentSystemModeIdentifier() ?? InputModes.mixed,
            display: display, status: status, keyPoster: keyPoster)
        session.onActivity = { [weak self] in self?.flushWhenIdle() }
        return session
    }

    /// The entry of hoho type selected in the input menu, nil when another
    /// input source is selected.
    public func currentSystemModeIdentifier() -> String? {
        readSystemMode()
    }

    /// Tests put a fixed answer here instead of asking the system.
    var readSystemMode: () -> String? = AppContext.selectedEntryFromSystem

    private static func selectedEntryFromSystem() -> String? {
        guard let identifier = InputSources.currentIdentifier() else { return nil }
        return InputModes.mode(forIdentifier: identifier) == nil ? nil : identifier
    }

    // MARK: The selected input source

    /// Started by `runInputMethod`, not in tests.
    private var sourceWatcher: InputSourceWatcher?

    func watchInputSources() {
        let watcher = InputSourceWatcher(system: SystemInputSources(), schedule: mainQueueScheduler)
        watcher.onLeft = { [weak self] in self?.activeController?.otherInputSourceSelected() }
        watcher.start()
        sourceWatcher = watcher
    }

    // MARK: Writing learning to disk

    public func flushWhenIdle() {
        cancelFlush?()
        cancelFlush = mainQueueScheduler(Self.idleFlushDelay) { [weak self] in
            self?.flushNow()
        }
    }

    public func flushNow() {
        cancelFlush?()
        cancelFlush = nil
        engine?.flush()
    }

    /// Ends this process so that the installed copy starts afresh: the system
    /// starts an input method again when a field asks for it, and `open` is
    /// asked to do so sooner. Learning is written first.
    public func restart() {
        flushNow()
        Log.note("restarted from the input menu")
        let relaunch = Process()
        relaunch.executableURL = URL(fileURLWithPath: "/bin/sh")
        relaunch.arguments = ["-c", "sleep 0.5; /usr/bin/open -g \"$0\"", Bundle.main.bundlePath]
        try? relaunch.run()
        exit(0)
    }

    /// Asks Terminal to run mac/scripts/redeploy.sh of the source this copy
    /// was built from: it takes the newest main, builds and installs. When
    /// Terminal cannot be asked, the command is shown to run by hand.
    public func redeploy() {
        guard let root = BuildInfo.sourceRoot else { return }
        let script = root + "/mac/scripts/redeploy.sh"
        let quoted = script
            .replacingOccurrences(of: "\\", with: "\\\\")
            .replacingOccurrences(of: "\"", with: "\\\"")
        let source = """
            tell application "Terminal"
                activate
                do script "'\(quoted)'"
            end tell
            """
        var failure: NSDictionary?
        Log.note("redeploy asked from the input menu")
        if NSAppleScript(source: source)?.executeAndReturnError(&failure) == nil {
            Log.error("Terminal could not be asked to redeploy", detail: failure?.description)
            let alert = NSAlert()
            alert.messageText = Strings.text("redeploy.failed", "開不到 Terminal。請在 Terminal 自己執行：")
            alert.informativeText = script
            NSApp.activate(ignoringOtherApps: true)
            alert.runModal()
        }
    }

    /// `kill` and logging out end the process with a signal; write learning first.
    public func flushOnTermination() {
        for number in [SIGTERM, SIGINT, SIGHUP] {
            signal(number, SIG_IGN)
            let source = DispatchSource.makeSignalSource(signal: number, queue: .main)
            source.setEventHandler { [weak self] in
                self?.flushNow()
                Log.event("stopped by signal")
                exit(0)
            }
            source.resume()
            signalSources.append(source)
        }
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationWillTerminate(_ notification: Notification) {
        AppContext.shared.flushNow()
    }
}

/// The input method's whole `main`.
///
/// The system starts it with no arguments. The install scripts start it with
/// one of these instead; none of them selects an input source:
///
///   --register   tells the system about this bundle
///   --enable     asks the system to add its entries to the input menu
///                (macOS 26 opens System Settings for the user to do it)
///   --disable    takes its entries out of the input menu
///   --status     prints its input sources as the system sees them
///
/// Two more are for checking a build without selecting the input method. Both
/// use the engine and dictionaries of this bundle, a text field in memory and
/// a temporary user folder, so nothing is learned from them:
///
///   --selftest   types fixed test input through the whole shell and prints each step
///   --benchmark  times each key through the shell
///
/// And one for the user:
///
///   --install    registers this bundle and, when none of its entries is in the
///                input menu yet, asks the system to add them (the installer)
///   --settings   asks the running input method to open its settings window;
///                with none running, opens it in this process until it is closed
public func runInputMethod() -> Never {
    // Before anything lays out a candidate window, also in --selftest and --benchmark.
    HohoFonts.registerBundled()
    switch CommandLine.arguments.dropFirst().first {
    case "--register":
        let result = InputSources.register(bundlePath: Bundle.main.bundlePath)
        result.log.forEach { print($0) }
        exit(result.ok ? 0 : 1)
    case "--enable":
        InputSources.requestEnable().forEach { print($0) }
        exit(0)
    case "--install":
        // The installer's last step: register, and on a first install ask the
        // system to add the entries (macOS 26 opens System Settings for that).
        // An update calls nothing more, since calling TIS again after the
        // bundle was replaced upsets the input menu.
        let result = InputSources.register(bundlePath: Bundle.main.bundlePath)
        result.log.forEach { print($0) }
        if result.ok && InputSources.enabledIdentifiers().isEmpty {
            InputSources.requestEnable().forEach { print($0) }
        }
        exit(result.ok ? 0 : 1)
    case "--disable":
        InputSources.disable().forEach { print($0) }
        exit(0)
    case "--status":
        print(InputSources.status())
        exit(0)
    case "--selftest":
        exit(SelfTest.run(dictionaryFolder: AppContext.dictionaryFolder) ? 0 : 1)
    case "--benchmark":
        exit(SelfTest.benchmark(dictionaryFolder: AppContext.dictionaryFolder) ? 0 : 1)
    case "--settings":
        SettingsWindowController.runFromCommandLine()
    default:
        break
    }

    let app = NSApplication.shared
    let delegate = AppDelegate()
    app.delegate = delegate

    let context = AppContext.shared
    let welcome = WelcomeWindow()
    welcome.prepare()
    context.welcome = welcome
    guard context.startServer() else { exit(1) }
    SettingsWindowController.shared.listenForOpenRequests()
    context.watchInputSources()
    context.flushOnTermination()
    context.openEngineIfNeeded()
    if let launched = processStartDate() {
        Log.timing(
            "ready after process start", milliseconds: Date().timeIntervalSince(launched) * 1000)
    }
    withExtendedLifetime(delegate) {
        app.run()
    }
    exit(0)
}

/// When the system started this process.
func processStartDate() -> Date? {
    var info = kinfo_proc()
    var size = MemoryLayout<kinfo_proc>.stride
    var name: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()]
    guard sysctl(&name, UInt32(name.count), &info, &size, nil, 0) == 0 else { return nil }
    let start = info.kp_proc.p_starttime
    return Date(timeIntervalSince1970: Double(start.tv_sec) + Double(start.tv_usec) / 1e6)
}
