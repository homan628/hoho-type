import AppKit
import SwiftUI
import UniformTypeIdentifiers

private func S(_ key: String, _ fallback: String) -> String { Strings.text(key, fallback) }

/// One app in the list of apps in which nothing is learned.
struct NoLearningApp: Identifiable, Equatable {
    /// The bundle identifier.
    let id: String
    let name: String
    let icon: NSImage?

    /// Names for the apps in the list by default, when they are not installed.
    static let knownNames = [
        "com.1password.1password": "1Password",
        "com.agilebits.onepassword7": "1Password 7",
        "com.bitwarden.desktop": "Bitwarden",
        "com.apple.Passwords": "Passwords",
        "com.apple.keychainaccess": "Keychain Access",
    ]

    static func lookUp(_ identifier: String) -> NoLearningApp {
        guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: identifier) else {
            return NoLearningApp(id: identifier, name: knownNames[identifier] ?? identifier, icon: nil)
        }
        var name = FileManager.default.displayName(atPath: url.path)
        if name.hasSuffix(".app") { name.removeLast(4) }
        return NoLearningApp(id: identifier, name: name, icon: NSWorkspace.shared.icon(forFile: url.path))
    }
}

/// The 學習 section: whether to learn, the apps that never learn, and the
/// learning file (export, merge, clear).
struct LearningSettingsView: View {
    @ObservedObject var model: TypingSettingsModel
    @StateObject private var lookup: LearningLookup

    init(model: TypingSettingsModel) {
        self.model = model
        _lookup = StateObject(wrappedValue: LearningLookup { model.dailyAccess })
    }

    /// What the last export, merge or clear did.
    @State private var message: String?

    private var learning: Binding<Bool> {
        Binding(get: { model.values.learning }, set: { model.set(TypingSettings.Key.learning, $0) })
    }

    private func count(_ key: String, _ path: KeyPath<TypingSettings, Int>) -> Binding<Int> {
        Binding(get: { model.values[keyPath: path] }, set: { model.set(key, $0) })
    }

    /// Preserve custom thresholds read from the engine alongside the presets.
    static func times(_ now: Int, never: String) -> [(value: Int, title: String)] {
        var values = [0, 2, 3, 6, 10]
        if !values.contains(now) { values.append(now) }
        return values.sorted().map { value in
            (value, value == 0 ? never : String(format: S("settings.times", "%d 次"), value))
        }
    }

    var lockDetail: String? {
        let values = model.values
        guard values.pinAfter > 0, values.lockAfter > 0 else { return nil }
        let total = values.pinAfter + values.lockAfter
        return String(
            format: S("settings.lockAfter.detail", "連打同一字詞 %d 次可鎖定首選。要更換，連打另一字詞，或在混打時同碼連選它 %d 次。"),
            total, total * 2)
    }

    var body: some View {
        if !model.available {
            Text(S("settings.typing.unavailable", "無法啟動引擎，暫時無法更改設定。"))
                .bodyStyle(14, color: Role.fgSecondary)
                .padding(.top, 20)
        } else {
            VStack(alignment: .leading, spacing: 0) {
                GroupLabel(title: S("settings.group.learning", "候選字排序"))
                SettingsSwitch(
                    title: S("settings.learning", "記住選字習慣"),
                    detail: S("settings.learning.detail", "關閉後會保留並繼續使用已有的學習記錄。"),
                    isOn: learning)
                DisclosureGroup(S("settings.advancedLearning", "進階排序設定")) {
                    SettingRow(
                        title: S("settings.pinAfter", "成為首選所需連選次數"),
                        detail: S(
                            "settings.pinAfter.detail",
                            "同一輸入碼連選同一候選字，第二次按 2 倍、第三次按 3 倍計分。改選其他候選字時重設倍率。")
                    ) {
                        Select(
                            selection: count(TypingSettings.Key.pinAfter, \.pinAfter),
                            options: Self.times(model.values.pinAfter, never: S("settings.pinAfter.never", "不自動提升")))
                    }
                    SettingRow(
                        title: S("settings.lockAfter", "成為首選後再連選幾次鎖定"),
                        detail: lockDetail
                    ) {
                        Select(
                            selection: count(TypingSettings.Key.lockAfter, \.lockAfter),
                            options: Self.times(model.values.lockAfter, never: S("settings.lockAfter.never", "不鎖定")))
                            .disabled(model.values.pinAfter == 0)
                    }
                }
                .font(.text(15)).foregroundStyle(Role.fg)
                .padding(.vertical, 12)
                Hairline()
                LearningLookupView(lookup: lookup)
                GroupLabel(title: S("settings.group.privacy", "私隱"))
                apps
                Hairline()

                GroupLabel(title: S("settings.group.records", "學習記錄"))
                Text(S(
                    "settings.records.detail",
                    "選字次數和詞語組合只儲存在這部 Mac。"))
                    .bodyStyle(13, color: Role.fgTertiary)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.vertical, 10)
                Hairline()
                SettingRow(
                    title: S("settings.export", "匯出"),
                    detail: S("settings.export.detail", "檔案以明文儲存輸入碼、字詞和組詞記錄。")
                ) {
                    Button(S("settings.export.button", "匯出…"), action: export).buttonStyle(ActionButtonStyle())
                }
                SettingRow(
                    title: S("settings.import", "合併另一部電腦的記錄"),
                    detail: S("settings.import.detail", "合併時將兩份記錄的選擇次數相加。")
                ) {
                    Button(S("settings.import.button", "選擇檔案…"), action: importFile).buttonStyle(ActionButtonStyle())
                }
                SettingRow(
                    title: S("settings.clear", "清除學習記錄"),
                    detail: S("settings.clear.detail", "此操作無法復原。個人字典會保留。"),
                    divider: false
                ) {
                    Button(S("settings.clear.button", "清除…"), action: clear)
                        .buttonStyle(ActionButtonStyle(destructive: true))
                }
                if let message {
                    Text(message).bodyStyle(13, color: Role.fgSecondary).padding(.top, 6)
                }
            }
        }
    }

    private var apps: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(S("settings.noLearningApps", "不學習的應用程式")).font(.text(15)).foregroundStyle(Role.fg)
            VStack(spacing: 0) {
                ForEach(model.values.noLearningApps.map(NoLearningApp.lookUp)) { app in
                    HStack(spacing: 10) {
                        Group {
                            if let icon = app.icon {
                                Image(nsImage: icon).resizable()
                            } else {
                                RoundedRectangle(cornerRadius: 5).fill(Role.fill2)
                            }
                        }
                        .frame(width: 22, height: 22)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(app.name).font(.text(14)).foregroundStyle(Role.fg).lineLimit(1)
                            if app.name != app.id {
                                Text(app.id).bodyStyle(12, color: Role.fgTertiary).lineLimit(1)
                            }
                        }
                        Spacer(minLength: 12)
                        Button(S("settings.noLearningApps.remove", "移除")) { remove(app.id) }
                            .buttonStyle(ActionButtonStyle())
                    }
                    .padding(.vertical, 6)
                }
            }
            Button(S("settings.noLearningApps.add", "加入應用程式…"), action: addApps).buttonStyle(ActionButtonStyle())
        }
        .padding(.vertical, 12)
    }

    private func remove(_ identifier: String) {
        model.set(TypingSettings.Key.noLearningApps, model.values.noLearningApps.filter { $0 != identifier })
    }

    private func addApps() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.application]
        panel.allowsMultipleSelection = true
        panel.canChooseDirectories = false
        panel.directoryURL = URL(fileURLWithPath: "/Applications")
        panel.prompt = S("settings.noLearningApps.choose", "加入")
        guard panel.runModal() == .OK else { return }
        var apps = model.values.noLearningApps
        for url in panel.urls {
            if let identifier = Bundle(url: url)?.bundleIdentifier, !apps.contains(identifier) {
                apps.append(identifier)
            }
        }
        model.set(TypingSettings.Key.noLearningApps, apps)
    }

    private func export() {
        guard let files = model.learningFiles else { return }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.tabSeparatedText]
        panel.nameFieldStringValue = S("settings.export.name", "HoHo Type 學習記錄") + ".tsv"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        message = files.exportLearning(to: url)
            ? S("settings.export.done", "已匯出。")
            : S("settings.export.failed", "無法寫入檔案，匯出失敗。")
    }

    private func importFile() {
        guard let files = model.learningFiles else { return }
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.tabSeparatedText, .plainText]
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        guard files.importLearning(from: url) else {
            message = S("settings.import.failed", "無法合併，請檢查學習檔案及寫入權限。")
            return
        }
        lookup.clear()
        message = S("settings.import.done", "已合併。")
    }

    private func clear() {
        guard let files = model.learningFiles else { return }
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = S("settings.clear.confirm", "清除所有學習記錄？")
        alert.informativeText = S("settings.clear.confirm.detail", "自動學習的詞彙及排序將會清除，個人字典會保留。此操作無法復原，如需保留記錄，請先匯出。")
        let clear = alert.addButton(withTitle: S("settings.clear.confirm.ok", "清除學習記錄"))
        if #available(macOS 11.0, *) { clear.hasDestructiveAction = true }
        alert.addButton(withTitle: S("settings.clear.confirm.cancel", "取消"))
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        guard files.tryClearLearning() else {
            message = S("settings.clear.failed", "無法完整清除學習記錄，請檢查檔案權限後重試。")
            return
        }
        lookup.clear()
        message = S("settings.clear.done", "已清除學習記錄。")
    }
}
