import AppKit
import CoreText

/// The fonts of the candidate window, the badge and the settings window:
/// Barlow (bundled, OFL) for Latin and numbers, PingFang HK for Chinese and
/// Hiragino Sans first for text with kana. Every font falls back to the
/// system's when it is missing.
public enum HohoFonts {
    public static let barlow = "Barlow-Regular"
    public static let barlowMedium = "Barlow-Medium"
    public static let condensedSemiBold = "BarlowCondensed-SemiBold"
    public static let semiCondensedMedium = "BarlowSemiCondensed-Medium"

    private static var registeredFolders: Set<String> = []

    /// Registers the .ttf files in `folder` for this process. Safe to call again.
    public static func register(folder: URL) {
        guard !registeredFolders.contains(folder.path) else { return }
        registeredFolders.insert(folder.path)
        cache.removeAll()
        let files = (try? FileManager.default.contentsOfDirectory(
            at: folder, includingPropertiesForKeys: nil)) ?? []
        for file in files where file.pathExtension.lowercased() == "ttf" {
            CTFontManagerRegisterFontsForURL(file as CFURL, .process, nil)
        }
    }

    /// The bundle's Contents/Resources/Fonts.
    public static func registerBundled() {
        guard let resources = Bundle.main.resourceURL else { return }
        register(folder: resources.appendingPathComponent("Fonts", isDirectory: true))
    }

    /// Hiragana, katakana and their marks.
    public static func hasKana(_ string: String) -> Bool {
        string.unicodeScalars.contains { scalar in
            (0x3041...0x30FF).contains(scalar.value) || (0x31F0...0x31FF).contains(scalar.value)
                || (0xFF66...0xFF9F).contains(scalar.value)
        }
    }

    /// Fonts already made: making one with a cascade list is slow and every
    /// key lays the candidate window out again. Used from the main thread only.
    private static var cache: [String: NSFont] = [:]

    private static func cached(_ key: String, _ make: () -> NSFont) -> NSFont {
        if let font = cache[key] { return font }
        let font = make()
        cache[key] = font
        return font
    }

    /// Barlow with PingFang HK after it, or Hiragino Sans then PingFang HK when
    /// the text has kana; the system font when Barlow is not there.
    public static func text(_ string: String, size: CGFloat, medium: Bool = false) -> NSFont {
        let kana = hasKana(string)
        return cached("text \(size) \(medium) \(kana)") {
            let chinese = medium ? "PingFangHK-Medium" : "PingFangHK-Regular"
            let japanese = medium ? "HiraginoSans-W5" : "HiraginoSans-W4"
            let cascade = kana ? [japanese, chinese] : [chinese]
            let base = NSFont(name: medium ? barlowMedium : barlow, size: size)
                ?? .systemFont(ofSize: size, weight: medium ? .medium : .regular)
            let descriptor = base.fontDescriptor.addingAttributes([
                .cascadeList: cascade.map { NSFontDescriptor(name: $0, size: size) },
            ])
            return NSFont(descriptor: descriptor, size: size) ?? base
        }
    }

    /// Barlow with figures of one width, so numbers line up.
    public static func numbers(name: String, size: CGFloat, fallbackWeight: NSFont.Weight) -> NSFont {
        cached("numbers \(name) \(size)") {
            guard let base = NSFont(name: name, size: size) else {
                return .monospacedDigitSystemFont(ofSize: size, weight: fallbackWeight)
            }
            let descriptor = base.fontDescriptor.addingAttributes([
                .featureSettings: [[
                    NSFontDescriptor.FeatureKey.typeIdentifier: kNumberSpacingType,
                    NSFontDescriptor.FeatureKey.selectorIdentifier: kMonospacedNumbersSelector,
                ]],
            ])
            return NSFont(descriptor: descriptor, size: size) ?? base
        }
    }
}

/// The interface's words: the bundle's Localizable.strings in the language the
/// user chose (or the system's), or a table the preview tool loads to draw
/// another language.
public enum Strings {
    /// When set, words come from here instead of the bundle.
    public static var table: [String: String]?
    /// The chosen language's folder; nil follows the system.
    private static var chosen: Bundle?

    public static func text(_ key: String, _ fallback: String) -> String {
        if let table { return table[key] ?? fallback }
        return (chosen ?? Bundle.main).localizedString(forKey: key, value: fallback, table: nil)
    }

    /// Takes the words from `<resources>/<language>.lproj` from now on; nil (or
    /// a language the bundle does not have) follows the system again.
    public static func use(_ language: InterfaceLanguage, resources: URL? = Bundle.main.resourceURL) {
        chosen = language.folder.flatMap { folder in
            resources.flatMap { Bundle(url: $0.appendingPathComponent("\(folder).lproj")) }
        }
    }

    /// Reads `<resources>/<language>.lproj/Localizable.strings`.
    public static func load(resources: URL, language: String) -> [String: String]? {
        let file = resources.appendingPathComponent("\(language).lproj/Localizable.strings")
        return NSDictionary(contentsOf: file) as? [String: String]
    }
}
