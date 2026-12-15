import AppKit
import SwiftUI

private func S(_ key: String, _ fallback: String) -> String { Strings.text(key, fallback) }

/// A shortcut key and the text it expands to are stored separately from
/// ranked dictionary words. Neither the semicolon nor a preview is saved.
final class SnippetEditor: ObservableObject {
    private let access: () -> DailyAccess?
    @Published private(set) var entries: [QuickPhrase] = []
    @Published private(set) var available = false

    init(access: @escaping () -> DailyAccess?) {
        self.access = access
        reload()
    }

    func reload() {
        let result = access()?.snippets()
        available = result != nil
        entries = (result ?? []).sorted { $0.key < $1.key }
    }

    static func key(_ input: String) -> String? {
        var code = input.trimmingCharacters(in: .whitespacesAndNewlines)
        if code.first == ";" || code.first == "；" { code.removeFirst() }
        guard (1...32).contains(code.utf8.count),
              code.utf8.allSatisfy({ (65...90).contains($0) || (97...122).contains($0) })
        else { return nil }
        return code.lowercased()
    }

    static func validText(_ text: String) -> Bool {
        !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            && text.unicodeScalars.count <= 4096 && !text.utf8.contains(0)
    }

    func canSave(key: String, text: String, replacing original: String?) -> Bool {
        guard let code = Self.key(key), Self.validText(text) else { return false }
        if let original {
            return code == original && entries.contains { $0.key == code && $0.text != text }
        }
        return !entries.contains { $0.key == code }
    }

    @discardableResult
    func save(key: String, text: String, replacing original: String? = nil) -> Bool {
        guard canSave(key: key, text: text, replacing: original), let code = Self.key(key),
              access()?.setSnippet(key: code, text: text) == true else { return false }
        reload()
        return true
    }

    @discardableResult
    func remove(key: String) -> Bool {
        guard entries.contains(where: { $0.key == key }),
              access()?.setSnippet(key: key, text: "") == true else { return false }
        reload()
        return true
    }
}

struct QuickPhrasesView: View {
    @ObservedObject var model: TypingSettingsModel
    @StateObject private var editor: SnippetEditor
    @State private var key = ""
    @State private var text = ""
    @State private var editing: String?
    @State private var pendingRemoval: String?
    @State private var failed = false
    @FocusState private var focus: Field?
    private enum Field { case key, text }

    init(model: TypingSettingsModel) {
        self.model = model
        _editor = StateObject(wrappedValue: SnippetEditor { model.dailyAccess })
    }

    private var guidance: String {
        if failed { return S("dictionary.failed", "無法儲存變更，請再試一次。") }
        if !key.isEmpty && SnippetEditor.key(key) == nil {
            return S("snippet.invalid", "快捷碼限 1 至 32 個英文字母。")
        }
        if !text.isEmpty && !SnippetEditor.validText(text) {
            return S("snippet.invalidText", "請輸入 1 至 4,096 個字元。")
        }
        if editing == nil && editor.entries.contains(where: { $0.key == SnippetEditor.key(key) }) {
            return S("snippet.duplicate", "這個快捷碼已存在，請在下方選擇「編輯」。")
        }
        return S("snippet.tokens", "可輸入多行。{date} 和 {time} 會換成當天日期和目前時間。")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingsSwitch(
                title: S("snippet.enable", "使用快捷短語"),
                detail: model.values.quickPhrases
                    ? S("snippet.usage", "在「中」模式輸入 ;date 或 ;time，按 Space 或 Return 展開。")
                    : S("snippet.disabled", "先開啟「使用快捷短語」，再新增或展開短語。"),
                isOn: Binding(get: { model.values.quickPhrases },
                              set: { model.set(TypingSettings.Key.quickPhrases, $0) }))
            if editor.available {
                HStack(spacing: 10) {
                    HStack(spacing: 2) {
                        Text(verbatim: ";").foregroundStyle(Role.fgTertiary)
                        TextField(S("snippet.key", "快捷碼"), text: Binding(
                            get: { key },
                            set: { input in
                                key = input.first == ";" || input.first == "；" ? String(input.dropFirst()) : input
                            }
                        ), prompt: Text(verbatim: "sig"))
                            .textFieldStyle(.plain).focused($focus, equals: .key)
                            .disabled(editing != nil)
                            .autocorrectionDisabled()
                            .onSubmit { focus = .text }
                    }
                    .font(.system(size: 14, design: .monospaced))
                    .padding(.horizontal, 10).frame(width: 175, height: 32)
                    .overlay(border(.key))
                    Spacer(minLength: 6)
                    if editing != nil || !text.isEmpty || !key.isEmpty {
                        Button(S("settings.clear.confirm.cancel", "取消")) { clearDraft() }
                            .buttonStyle(ActionButtonStyle())
                    }
                    Button(editing == nil ? S("dictionary.add", "新增") : S("snippet.save", "儲存")) {
                        if editor.save(key: key, text: text, replacing: editing) { clearDraft() }
                        else { failed = true }
                    }
                    .buttonStyle(ActionButtonStyle())
                    .disabled(!model.values.quickPhrases || !editor.canSave(key: key, text: text, replacing: editing))
                }
                .padding(.vertical, 12)
                TextEditor(text: $text)
                    .font(.text(14)).focused($focus, equals: .text)
                    .scrollContentBackground(.hidden)
                    .autocorrectionDisabled()
                    .padding(6).frame(height: 106)
                    .overlay(alignment: .topLeading) {
                        if text.isEmpty {
                            Text(S("snippet.text", "短語內容")).bodyStyle(14, color: Role.fgTertiary)
                                .padding(.horizontal, 11).padding(.vertical, 8)
                                .allowsHitTesting(false).accessibilityHidden(true)
                        }
                    }
                    .overlay(border(.text))
                    .accessibilityLabel(S("snippet.text", "短語內容"))
                Text(guidance).bodyStyle(13, color: failed ? Role.danger : Role.fgTertiary)
                    .fixedSize(horizontal: false, vertical: true).padding(.vertical, 8)
                if editor.entries.isEmpty {
                    Text(S("snippet.examples", ";sig 需先新增。在快捷碼欄填 sig，再輸入內容。"))
                        .bodyStyle(13, color: Role.fgSecondary).fixedSize(horizontal: false, vertical: true)
                        .padding(.vertical, 8)
                } else {
                    GroupLabel(title: S("snippet.saved", "已儲存的快捷碼"))
                }
                LazyVStack(spacing: 0) {
                    ForEach(editor.entries, id: \.key) { entry in
                        Hairline()
                        row(entry)
                    }
                }
            } else {
                Text(S("dictionary.unavailable", "暫時無法讀取個人字典。"))
                    .bodyStyle(14, color: Role.fgSecondary).padding(.top, 20)
            }
        }
        .onChange(of: model.available) { _ in editor.reload() }
        .onChange(of: key) { _ in failed = false }
        .onChange(of: text) { _ in failed = false }
        .alert(
            String(format: S("snippet.remove", "移除快捷碼 ;%@？"), pendingRemoval ?? ""),
            isPresented: Binding(get: { pendingRemoval != nil }, set: { if !$0 { pendingRemoval = nil } }),
            presenting: pendingRemoval
        ) { code in
            Button(S("dictionary.remove", "移除"), role: .destructive) {
                if !editor.remove(key: code) { failed = true }
                else if editing == code { clearDraft() }
            }
            Button(S("settings.clear.confirm.cancel", "取消"), role: .cancel) {}
        }
    }

    private func border(_ field: Field) -> some View {
        RoundedRectangle(cornerRadius: Radius.control)
            .strokeBorder(focus == field ? Role.focus : Role.ruleStrong, lineWidth: 1)
    }

    private func row(_ entry: QuickPhrase) -> some View {
        HStack(spacing: 10) {
            Text(verbatim: ";" + entry.key).font(.system(size: 14, design: .monospaced))
                .foregroundStyle(Role.accentText).lineLimit(1)
                .frame(width: 110, alignment: .leading).help(";" + entry.key)
            Text(verbatim: entry.text).bodyStyle(14)
                .lineLimit(2).frame(maxWidth: .infinity, alignment: .leading)
            Button(S("snippet.edit", "編輯")) {
                key = entry.key
                editing = entry.key
                text = entry.text
                focus = .text
            }
            .buttonStyle(ActionButtonStyle())
            .disabled(editing != nil || !text.isEmpty)
            Button(S("dictionary.remove", "移除")) { pendingRemoval = entry.key }
                .buttonStyle(ActionButtonStyle())
        }
        .padding(.vertical, 10)
    }

    private func clearDraft() {
        key = ""
        text = ""
        editing = nil
        failed = false
        focus = .key
    }
}

/// Query a single input code, never load the entire learning file.
final class LearningLookup: ObservableObject {
    @Published private(set) var code: String?
    @Published private(set) var entries: [LearnedEntry] = []
    private let access: () -> DailyAccess?

    init(access: @escaping () -> DailyAccess?) { self.access = access }

    static func normalize(_ value: String) -> String? {
        let key = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (1...64).contains(key.utf8.count), key.utf8.allSatisfy({
            (65...90).contains($0) || (97...122).contains($0) || $0 == 45 || $0 == 39
        }) else { return nil }
        return key.lowercased()
    }

    func clear() {
        code = nil
        entries = []
    }

    @discardableResult
    func search(_ query: String) -> Bool {
        guard let key = Self.normalize(query),
              let rows = access()?.learningInfo(key: key) else {
            clear()
            return false
        }
        code = key
        entries = rows
        return true
    }

    @discardableResult
    func reset(_ key: String) -> Bool {
        guard code == key, !entries.isEmpty, access()?.resetLearning(key: key) == true else { return false }
        clear()
        return true
    }
}

extension LearnedEntry {
    var displayText: String {
        translationSource.map { "\($0) → \(text)" } ?? text
    }
}

struct LearningLookupView: View {
    @ObservedObject var lookup: LearningLookup
    @State private var search = ""
    @State private var message: String?
    @State private var confirming = false

    init(lookup: LearningLookup) {
        self.lookup = lookup
        _search = State(initialValue: lookup.code ?? "")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            GroupLabel(title: S("learning.lookup", "按輸入碼查看學習記錄"))
            HStack(spacing: 10) {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass").foregroundStyle(Role.fgTertiary)
                    TextField(S("learning.query", "輸入碼，例如 hi"), text: $search)
                        .textFieldStyle(.plain).font(.text(14))
                        .onSubmit { if LearningLookup.normalize(search) != nil { inspect() } }
                }
                .padding(.horizontal, 10).frame(height: 32)
                .background(RoundedRectangle(cornerRadius: Radius.control).fill(Role.raised))
                Button(S("learning.inspect", "查詢"), action: inspect)
                    .buttonStyle(ActionButtonStyle()).disabled(LearningLookup.normalize(search) == nil)
                if !lookup.entries.isEmpty {
                    Button(S("learning.reset", "重設此碼…")) { confirming = true }
                        .buttonStyle(ActionButtonStyle(destructive: true))
                }
            }
            if let message {
                Text(message).bodyStyle(13, color: Role.fgSecondary)
            }
            if !lookup.entries.isEmpty {
                Text(S("learning.score", "按最近選用日期排列。分數為選用次數乘以連選倍率。"))
                    .bodyStyle(13, color: Role.fgTertiary).fixedSize(horizontal: false, vertical: true)
                LazyVStack(spacing: 0) {
                    ForEach(Array(lookup.entries.enumerated()), id: \.offset) { _, row in
                        Hairline()
                        HStack(spacing: 10) {
                            Text(verbatim: row.displayText).bodyStyle(15).lineLimit(2)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .textSelection(.enabled)
                            VStack(alignment: .trailing, spacing: 3) {
                                Text(reason(row.reason)).bodyStyle(13, color: Role.accentText)
                                Text(String(format: S("learning.count", "選用 %ld 次 · 連選 %ld 次 · %ld 分"),
                                            row.count, row.streak, row.score))
                                    .bodyStyle(13, color: Role.fgSecondary).monospacedDigit()
                                if !row.day.isEmpty {
                                    Text(String(format: S("learning.day", "最近選用 %@"), row.day))
                                        .bodyStyle(12, color: Role.fgTertiary)
                                }
                            }.fixedSize()
                        }.padding(.vertical, 9)
                    }
                }
            }
        }
        .onChange(of: search) { _ in lookup.clear(); message = nil }
        .alert(
            String(format: S("learning.reset.title", "重設「%@」的學習記錄？"), lookup.code ?? ""),
            isPresented: $confirming
        ) {
            Button(S("learning.reset.ok", "重設"), role: .destructive) {
                guard let key = lookup.code else { return }
                message = lookup.reset(key)
                    ? S("learning.reset.done", "已重設此輸入碼。")
                    : S("learning.failed", "無法處理學習記錄。")
            }
            Button(S("settings.clear.confirm.cancel", "取消"), role: .cancel) {}
        } message: {
            Text(S("learning.reset.detail", "將移除此輸入碼的選字記錄及相關的翻譯學習記錄。其他輸入碼及個人字典會保留。"))
        }
    }

    private func inspect() {
        if !lookup.search(search) { message = S("learning.failed", "無法處理學習記錄。") }
        else { message = lookup.entries.isEmpty ? S("learning.none", "此輸入碼尚無學習記錄。") : nil }
    }

    private func reason(_ value: String) -> String {
        switch value {
        case "locked": return S("learning.reason.locked", "已鎖定首選")
        case "leader": return S("learning.reason.leader", "常用首選")
        case "streak": return S("learning.reason.streak", "連續選用")
        case "frequency": return S("learning.reason.frequency", "選用次數")
        case "recent": return S("learning.reason.recent", "近期選用")
        case "correction": return S("learning.reason.correction", "改選記錄")
        case "context": return S("learning.reason.context", "常用搭配")
        default: return S("learning.reason.learned", "已學習")
        }
    }
}
