import AppKit
import Combine

/// Light or dark for the candidate window and the badge.
public enum ColorMode: String, CaseIterable {
    /// Whatever the system is set to (the default).
    case system
    case light
    case dark

    /// The appearance to give a view; nil follows the system.
    public var appearance: NSAppearance? {
        switch self {
        case .system: return nil
        case .light: return NSAppearance(named: .aqua)
        case .dark: return NSAppearance(named: .darkAqua)
        }
    }
}

/// How the candidates are arranged.
public enum CandidateArrangement: String, CaseIterable {
    /// One per row (the default).
    case vertical
    /// All on one line.
    case horizontal
}

/// Which sources appear beside candidates. This never changes their order.
public enum CandidateSourceLabels: String, CaseIterable {
    case full
    case compact
    case off
}

/// How the highlighted candidate is marked.
public enum HighlightStyle: String, CaseIterable {
    /// A light tint of the colour with the colour's dark ink (the default).
    case wash
    /// The colour itself with white (or ink) text.
    case solid
}

/// The badge next to the caret that shows the mode.
public enum BadgeStyle: String, CaseIterable {
    /// A small dark label, light in dark mode (the default).
    case tag
    /// The candidate window's card with the mode in a square of the wash.
    case card
    /// No badge.
    case hidden
}

/// The language of the settings window and the input menu.
public enum InterfaceLanguage: String, CaseIterable {
    /// The first of the system's languages that hoho type has (the default).
    case system
    case traditionalChinese = "zh-Hant"
    case english = "en"
    case japanese = "ja"

    /// The `.lproj` to read the words from; nil follows the system.
    public var folder: String? { self == .system ? nil : rawValue }
}

/// The shell's own appearance settings. They are not the engine's: they live
/// in the input method's user defaults, never in the engine's settings.json.
public struct AppearanceSettings: Equatable {
    public var colorMode: ColorMode = .system
    public var arrangement: CandidateArrangement = .vertical
    public var sourceLabels: CandidateSourceLabels = .full
    public var highlight: HighlightStyle = .wash
    public var color: ColorChoice = .preset(.blue)
    /// The user's own colour; kept while another colour is chosen.
    public var customColor = RGB(hex: 0x196DB6)
    public var badge: BadgeStyle = .tag
    public var language: InterfaceLanguage = .system

    public init(
        colorMode: ColorMode = .system, arrangement: CandidateArrangement = .vertical,
        sourceLabels: CandidateSourceLabels = .full, highlight: HighlightStyle = .wash,
        color: ColorChoice = .preset(.blue),
        customColor: RGB = RGB(hex: 0x196DB6), badge: BadgeStyle = .tag,
        language: InterfaceLanguage = .system
    ) {
        self.colorMode = colorMode
        self.arrangement = arrangement
        self.sourceLabels = sourceLabels
        self.highlight = highlight
        self.color = color
        self.customColor = customColor
        self.badge = badge
        self.language = language
    }

    // MARK: Stored form

    /// The keys in the user defaults.
    public enum Key {
        public static let colorMode = "appearance.colorMode"
        public static let arrangement = "appearance.arrangement"
        public static let sourceLabels = "appearance.sourceLabels"
        public static let highlight = "appearance.highlight"
        public static let color = "appearance.color"
        public static let customColor = "appearance.customColor"
        public static let badge = "appearance.badge"
        public static let language = "appearance.language"
        public static let all = [colorMode, arrangement, sourceLabels, highlight, color, customColor, badge, language]
    }

    /// "blue", "teal" … for a preset; "system"; "custom".
    public var colorName: String {
        switch color {
        case .preset(let preset): return preset.rawValue
        case .system: return "system"
        case .custom: return "custom"
        }
    }

    static func color(named name: String) -> ColorChoice? {
        switch name {
        case "system": return .system
        case "custom": return .custom
        default: return ColorPreset(rawValue: name).map(ColorChoice.preset)
        }
    }

    /// The settings as strings, the form the store keeps.
    public var stored: [String: String] {
        [
            Key.colorMode: colorMode.rawValue, Key.arrangement: arrangement.rawValue,
            Key.sourceLabels: sourceLabels.rawValue, Key.highlight: highlight.rawValue,
            Key.color: colorName,
            Key.customColor: customColor.hexString, Key.badge: badge.rawValue,
            Key.language: language.rawValue,
        ]
    }

    /// Reads the stored strings. A missing or unknown value is the default.
    public init(stored: [String: String]) {
        self.init()
        if let value = stored[Key.colorMode].flatMap(ColorMode.init(rawValue:)) { colorMode = value }
        if let value = stored[Key.arrangement].flatMap(CandidateArrangement.init(rawValue:)) {
            arrangement = value
        }
        if let value = stored[Key.sourceLabels].flatMap(CandidateSourceLabels.init(rawValue:)) {
            sourceLabels = value
        }
        if let value = stored[Key.highlight].flatMap(HighlightStyle.init(rawValue:)) { highlight = value }
        if let value = stored[Key.color].flatMap(Self.color(named:)) { color = value }
        if let value = stored[Key.customColor].flatMap(RGB.init(hexString:)) { customColor = value }
        if let value = stored[Key.badge].flatMap(BadgeStyle.init(rawValue:)) { badge = value }
        if let value = stored[Key.language].flatMap(InterfaceLanguage.init(rawValue:)) { language = value }
    }
}

/// Where the appearance settings are kept.
public protocol AppearanceStore: AnyObject {
    func load() -> AppearanceSettings
    func save(_ settings: AppearanceSettings)
}

/// The input method's user defaults (its own domain, org.hohotype.inputmethod.HohoType).
public final class DefaultsAppearanceStore: AppearanceStore {
    private let defaults: UserDefaults

    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
    }

    public func load() -> AppearanceSettings {
        var stored: [String: String] = [:]
        for key in AppearanceSettings.Key.all {
            if let value = defaults.string(forKey: key) { stored[key] = value }
        }
        return AppearanceSettings(stored: stored)
    }

    public func save(_ settings: AppearanceSettings) {
        for (key, value) in settings.stored {
            defaults.set(value, forKey: key)
        }
    }
}

/// Settings in memory only: for tests and the preview tool.
public final class MemoryAppearanceStore: AppearanceStore {
    public private(set) var saved: AppearanceSettings
    public private(set) var saveCount = 0

    public init(_ settings: AppearanceSettings = AppearanceSettings()) {
        saved = settings
    }

    public func load() -> AppearanceSettings { saved }

    public func save(_ settings: AppearanceSettings) {
        saved = settings
        saveCount += 1
    }
}

/// The appearance settings while the process runs: the candidate window, the
/// badge and the settings window all read this one, so a change shows at once.
/// Used from the main thread only.
public final class AppearanceModel: ObservableObject {
    @Published public var settings: AppearanceSettings {
        didSet {
            guard settings != oldValue else { return }
            store.save(settings)
            for observer in observers.values { observer(settings) }
        }
    }

    private let store: AppearanceStore
    private var observers: [Int: (AppearanceSettings) -> Void] = [:]
    private var nextObserver = 0

    public init(store: AppearanceStore) {
        self.store = store
        settings = store.load()
    }

    /// Calls `observer` after every change. Returns a token for `removeObserver`.
    @discardableResult
    public func observe(_ observer: @escaping (AppearanceSettings) -> Void) -> Int {
        let token = nextObserver
        nextObserver += 1
        observers[token] = observer
        return token
    }

    public func removeObserver(_ token: Int) {
        observers[token] = nil
    }

    /// The store for this process: the user defaults inside the input method's
    /// bundle, memory anywhere else (tests, hoho-tool), so nothing outside the
    /// input method's own domain is ever written.
    public static func defaultStore() -> AppearanceStore {
        Bundle.main.bundleIdentifier == InputModes.bundleIdentifier
            ? DefaultsAppearanceStore() : MemoryAppearanceStore()
    }
}
