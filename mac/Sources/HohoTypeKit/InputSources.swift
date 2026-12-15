import Carbon
import Foundation

/// hoho type's entries as the system's Text Input Sources sees them. Used by
/// the install scripts, which never select an input source, and by
/// `InputSourceWatcher` (the selected source; `select` after unlocking).
public enum InputSources {
    /// The identifier of the input source selected now.
    public static func currentIdentifier() -> String? {
        guard let source = TISCopyCurrentKeyboardInputSource()?.takeRetainedValue() else { return nil }
        return property(source, kTISPropertyInputSourceID, as: String.self)
    }

    /// True when the input source selected now is a plain keyboard layout (ABC,
    /// U.S. and the like), not an input method.
    public static func currentIsKeyboardLayout() -> Bool {
        guard let source = TISCopyCurrentKeyboardInputSource()?.takeRetainedValue() else { return false }
        return property(source, kTISPropertyInputSourceType, as: String.self)
            == (kTISTypeKeyboardLayout as String)
    }

    /// Selects the input source with this identifier if it is in the input menu.
    public static func select(identifier: String) -> Bool {
        let filter = [kTISPropertyInputSourceID as String: identifier] as CFDictionary
        let enabled = TISCreateInputSourceList(filter, false)?.takeRetainedValue() as? [TISInputSource] ?? []
        guard let source = enabled.first else { return false }
        return TISSelectInputSource(source) == noErr
    }

    public static func all() -> [TISInputSource] {
        let filter = [kTISPropertyBundleID as String: InputModes.bundleIdentifier] as CFDictionary
        return TISCreateInputSourceList(filter, true)?.takeRetainedValue() as? [TISInputSource] ?? []
    }

    static func property<T>(_ source: TISInputSource, _ key: CFString, as type: T.Type) -> T? {
        guard let pointer = TISGetInputSourceProperty(source, key) else { return nil }
        return Unmanaged<AnyObject>.fromOpaque(pointer).takeUnretainedValue() as? T
    }

    static func flag(_ source: TISInputSource, _ key: CFString) -> Bool {
        property(source, key, as: Bool.self) ?? false
    }

    static func identifier(_ source: TISInputSource) -> String {
        property(source, kTISPropertyInputSourceID, as: String.self) ?? "?"
    }

    /// Identifiers of hoho type's entries that are in the user's input menu.
    ///
    /// Asked of the system, in a process that has not registered or enabled
    /// anything itself (one that has sees its own request as already done).
    /// The saved list in com.apple.HIToolbox is not used: on macOS 26 it leaves
    /// out input methods that are in the menu.
    public static func enabledIdentifiers() -> [String] {
        let filter = [kTISPropertyBundleID as String: InputModes.bundleIdentifier] as CFDictionary
        let enabled = TISCreateInputSourceList(filter, false)?.takeRetainedValue() as? [TISInputSource] ?? []
        return enabled.map(identifier)
    }

    /// One block of text per input source.
    public static func status() -> String {
        let sources = all()
        guard !sources.isEmpty else {
            return "no input source of \(InputModes.bundleIdentifier) is registered"
        }
        let enabled = Set(enabledIdentifiers())
        var lines: [String] = []
        for source in sources {
            let id = identifier(source)
            let type = property(source, kTISPropertyInputSourceType, as: String.self) ?? "?"
            let name = property(source, kTISPropertyLocalizedName, as: String.self) ?? "?"
            let languages = property(source, kTISPropertyInputSourceLanguages, as: [String].self) ?? []
            let icon = property(source, kTISPropertyIconImageURL, as: URL.self)?.lastPathComponent ?? "-"
            lines.append(id)
            lines.append("  name: \(name)   type: \(type)")
            lines.append("  languages: \(languages.prefix(3).joined(separator: ","))   icon: \(icon)")
            lines.append(
                "  in the input menu: \(enabled.contains(id))"
                    + "   can be enabled: \(flag(source, kTISPropertyInputSourceIsEnableCapable))"
                    + "   can be selected: \(flag(source, kTISPropertyInputSourceIsSelectCapable))"
                    + "   selected: \(flag(source, kTISPropertyInputSourceIsSelected))")
        }
        return lines.joined(separator: "\n")
    }

    /// Tells the system about the bundle at `path`, so its entries can be added
    /// in System Settings. It does not add them.
    public static func register(bundlePath path: String) -> (ok: Bool, log: [String]) {
        let url = URL(fileURLWithPath: path)
        guard FileManager.default.fileExists(atPath: url.appendingPathComponent("Contents/Info.plist").path)
        else { return (false, ["not an app bundle: \(path)"]) }
        let status = TISRegisterInputSource(url as CFURL)
        guard status == noErr else { return (false, ["TISRegisterInputSource failed: \(status)"]) }
        return (true, ["registered \(path)"])
    }

    /// Asks the system to put hoho type's entries in the input menu.
    ///
    /// On macOS 26 this does not add them: the system opens System Settings in
    /// front of whatever the user is doing and leaves the adding to them there.
    /// So nothing calls it unless the user asks (`install.sh --enable`).
    public static func requestEnable() -> [String] {
        var log: [String] = []
        for source in all() where flag(source, kTISPropertyInputSourceIsEnableCapable) {
            let result = TISEnableInputSource(source)
            log.append(
                result == noErr
                    ? "asked the system to enable \(identifier(source))"
                    : "could not enable \(identifier(source)): \(result)")
        }
        return log
    }

    /// Takes hoho type's entries out of the input menu.
    public static func disable() -> [String] {
        var log: [String] = []
        let enabled = Set(enabledIdentifiers())
        for source in all() where enabled.contains(identifier(source)) {
            let result = TISDisableInputSource(source)
            log.append(
                result == noErr
                    ? "disabled \(identifier(source))"
                    : "could not disable \(identifier(source)): \(result)")
        }
        return log
    }
}
