import AppKit

/// A colour as sRGB components from 0 to 1, without alpha.
public struct RGB: Equatable, Hashable {
    public var red: Double
    public var green: Double
    public var blue: Double

    public init(_ red: Double, _ green: Double, _ blue: Double) {
        self.red = min(max(red, 0), 1)
        self.green = min(max(green, 0), 1)
        self.blue = min(max(blue, 0), 1)
    }

    /// 0xRRGGBB.
    public init(hex: UInt32) {
        self.init(
            Double((hex >> 16) & 0xFF) / 255, Double((hex >> 8) & 0xFF) / 255, Double(hex & 0xFF) / 255)
    }

    /// "#RRGGBB" or "RRGGBB"; nil for anything else.
    public init?(hexString: String) {
        var text = hexString.trimmingCharacters(in: .whitespaces)
        if text.hasPrefix("#") { text.removeFirst() }
        guard text.count == 6, let value = UInt32(text, radix: 16) else { return nil }
        self.init(hex: value)
    }

    /// The colour in sRGB; nil when it has no sRGB form (a pattern).
    public init?(_ color: NSColor) {
        guard let srgb = color.usingColorSpace(.sRGB) else { return nil }
        self.init(Double(srgb.redComponent), Double(srgb.greenComponent), Double(srgb.blueComponent))
    }

    public static let white = RGB(1, 1, 1)
    public static let black = RGB(0, 0, 0)

    /// "#RRGGBB".
    public var hexString: String {
        func byte(_ value: Double) -> Int { Int((value * 255).rounded()) }
        return String(format: "#%02X%02X%02X", byte(red), byte(green), byte(blue))
    }

    /// The colour `amount` of the way to `other` (0 is self, 1 is other), in sRGB.
    public func mixed(with other: RGB, _ amount: Double) -> RGB {
        RGB(
            red + (other.red - red) * amount, green + (other.green - green) * amount,
            blue + (other.blue - blue) * amount)
    }

    /// Relative luminance as WCAG 2 defines it.
    public var luminance: Double {
        func linear(_ c: Double) -> Double {
            c <= 0.03928 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
    }

    /// WCAG 2 contrast ratio, 1 to 21.
    public func contrast(with other: RGB) -> Double {
        let a = luminance + 0.05
        let b = other.luminance + 0.05
        return max(a, b) / min(a, b)
    }

    /// Distance in 0–255 sRGB steps, for "can the eye tell these two fills apart".
    func distance(to other: RGB) -> Double {
        let dr = (red - other.red) * 255
        let dg = (green - other.green) * 255
        let db = (blue - other.blue) * 255
        return (dr * dr + dg * dg + db * db).squareRoot()
    }

    public func color(alpha: Double = 1) -> NSColor {
        NSColor(srgbRed: red, green: green, blue: blue, alpha: alpha)
    }
}

/// The colours a user can pick for the candidate window and the badge.
public enum ColorPreset: String, CaseIterable {
    /// Default blue.
    case blue
    case teal
    case green
    case purple
    case pink
    case orange
    case red
    case ink

    /// The one colour the others are made from (the solid fill in light mode).
    public var base: RGB {
        switch self {
        case .blue: return RGB(hex: 0x196DB6)
        case .teal: return RGB(hex: 0x0D7A7C)
        case .green: return RGB(hex: 0x1F7A4D)
        case .purple: return RGB(hex: 0x6E4BC4)
        case .pink: return RGB(hex: 0xBA3E75)
        case .orange: return RGB(hex: 0xAB5517)
        case .red: return RGB(hex: 0xB42318)
        case .ink: return RGB(hex: 0x3A3F47)
        }
    }
}

/// What the colour setting holds.
public enum ColorChoice: Equatable, Hashable {
    case preset(ColorPreset)
    /// The system's accent colour, followed when it changes.
    case system
    /// The user's own colour (kept in `AppearanceSettings.customColor`).
    case custom
}

/// Fixed colours independent of the chosen accent.
public struct SurfaceColors: Equatable {
    public var surface: RGB
    public var ink: RGB
    public var ink3: RGB
    public var rule: RGB
    /// The faint line around the card: ink or white at 8%.
    public var ring: NSColor
    /// The page behind a preview (the text field).
    public var page: RGB
    public var tipBackground: RGB
    public var tipInk: RGB
    public var tipKey: RGB

    public static let light = SurfaceColors(
        surface: .white, ink: RGB(hex: 0x0E0F11), ink3: RGB(hex: 0x676C75), rule: RGB(hex: 0xE3E5E8),
        ring: NSColor(srgbRed: 14 / 255, green: 15 / 255, blue: 17 / 255, alpha: 0.08),
        page: .white,
        tipBackground: RGB(hex: 0x0E0F11), tipInk: .white, tipKey: RGB(hex: 0x9AA0A8))

    public static let dark = SurfaceColors(
        surface: RGB(hex: 0x1B1E23), ink: RGB(hex: 0xF1F3F5), ink3: RGB(hex: 0x8B929C),
        rule: RGB(hex: 0x23272D), ring: NSColor(white: 1, alpha: 0.08), page: RGB(hex: 0x0C0D10),
        tipBackground: RGB(hex: 0xF1F3F5), tipInk: RGB(hex: 0x0E0F11), tipKey: RGB(hex: 0x676C75))

    public static func of(dark: Bool) -> SurfaceColors { dark ? .dark : .light }
}

/// The colours that come from the chosen colour, for one of light or dark.
public struct AccentColors: Equatable {
    /// The highlighted row in the solid style.
    public var solid: RGB
    /// Text on `solid`: white or ink, whichever reads better.
    public var onSolid: RGB
    /// The highlighted row in the light style, the mode mark's square.
    public var wash: RGB
    /// Text on `wash`.
    public var accentInk: RGB
    /// The highlighted row's number on `wash`.
    public var pick: RGB

    /// Default blue accent.
    public static func twoBlue(dark: Bool) -> AccentColors {
        dark
            ? AccentColors(
                solid: RGB(hex: 0x1D6FB8), onSolid: .white, wash: RGB(hex: 0x0F2234),
                accentInk: RGB(hex: 0xA3CFF5), pick: RGB(hex: 0x5AA7EA))
            : AccentColors(
                solid: RGB(hex: 0x196DB6), onSolid: .white, wash: RGB(hex: 0xE8F1FA),
                accentInk: RGB(hex: 0x12548D), pick: RGB(hex: 0x196DB6))
    }

    /// Text on the wash needs this contrast (WCAG AA for normal text).
    public static let minimumInkContrast = 4.5
    /// The number on the wash, which is also told apart by its place.
    public static let minimumPickContrast = 3.0
    /// The wash must stand out from the card even when the colour is grey.
    static let minimumWashDistance = 18.0

    /// Every role colour from one base colour.
    ///
    /// Light: the solid fill is the base; the wash is about 10% of it over
    /// white; text on the wash is the base about 25% towards black; the number
    /// is the base. Dark: the solid fill is the base slightly lighter; the
    /// wash is about 20% of it over the dark card; text on the wash is the
    /// base about 60% towards white; the number is the base lighter. Each is
    /// pushed further (darker on light, lighter on dark) until it reads on the
    /// wash, and a grey base gets a stronger wash so the highlight still shows.
    public static func derived(from base: RGB, dark: Bool) -> AccentColors {
        let card = SurfaceColors.of(dark: dark).surface
        var washAmount = dark ? 0.20 : 0.10
        var wash = card.mixed(with: base, washAmount)
        while wash.distance(to: card) < minimumWashDistance, washAmount < 0.6 {
            washAmount += 0.05
            wash = card.mixed(with: base, washAmount)
        }
        // A colour too close to the card itself (white on light, the card's
        // grey on dark): a plain grey wash.
        var greyAmount = 0.04
        while wash.distance(to: card) < minimumWashDistance, greyAmount < 0.5 {
            wash = card.mixed(with: dark ? .white : .black, greyAmount)
            greyAmount += 0.02
        }

        let toward: RGB = dark ? .white : .black
        func reading(start: Double, minimum: Double) -> RGB {
            var amount = start
            var color = base.mixed(with: toward, amount)
            while color.contrast(with: wash) < minimum, amount < 1 {
                amount = min(amount + 0.05, 1)
                color = base.mixed(with: toward, amount)
            }
            return color
        }
        let accentInk = reading(start: dark ? 0.60 : 0.25, minimum: minimumInkContrast)
        let pick = reading(start: dark ? 0.35 : 0, minimum: minimumPickContrast)
        var solid = dark ? base.mixed(with: .white, 0.06) : base
        // The solid row must show on the card even for a colour close to it.
        var solidAmount = 0.1
        while solid.distance(to: card) < 2 * minimumWashDistance, solidAmount <= 1 {
            solid = base.mixed(with: toward, solidAmount)
            solidAmount += 0.1
        }
        return AccentColors(
            solid: solid, onSolid: textColor(on: solid, dark: dark), wash: wash,
            accentInk: accentInk, pick: pick)
    }

    /// White or the ink, whichever has the better contrast on `fill`.
    public static func textColor(on fill: RGB, dark: Bool) -> RGB {
        let ink = SurfaceColors.light.ink
        return fill.contrast(with: .white) >= fill.contrast(with: ink) ? .white : ink
    }

    /// The colours for a choice. `systemAccent` is the system's accent colour,
    /// used for `.system`; `custom` for `.custom`.
    public static func resolve(
        _ choice: ColorChoice, custom: RGB, systemAccent: RGB, dark: Bool
    ) -> AccentColors {
        switch choice {
        case .preset(.blue): return twoBlue(dark: dark)
        case .preset(let preset): return derived(from: preset.base, dark: dark)
        case .system: return derived(from: systemAccent, dark: dark)
        case .custom: return derived(from: custom, dark: dark)
        }
    }
}

/// Everything the candidate window and the badge are painted with.
public struct CandidatePalette: Equatable {
    public var surfaces: SurfaceColors
    public var accent: AccentColors
    public var dark: Bool

    public init(settings: AppearanceSettings, dark: Bool, systemAccent: RGB = SystemAccent.current()) {
        self.dark = dark
        surfaces = SurfaceColors.of(dark: dark)
        accent = AccentColors.resolve(
            settings.color, custom: settings.customColor, systemAccent: systemAccent, dark: dark)
    }
}

/// The system's accent colour (System Settings → Appearance).
public enum SystemAccent {
    /// The accent in sRGB; default blue when unavailable.
    public static func current() -> RGB {
        RGB(NSColor.controlAccentColor) ?? ColorPreset.blue.base
    }
}
