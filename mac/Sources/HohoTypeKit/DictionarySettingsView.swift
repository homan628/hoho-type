import AppKit
import Combine
import SwiftUI
import UniformTypeIdentifiers

private func S(_ key: String, _ fallback: String) -> String { Strings.text(key, fallback) }

/// Only explicit overrides are loaded. Neither search nor export reads automatic learning.
final class PersonalDictionary: ObservableObject {
    @Published private(set) var entries: [CandidatePreference] = []
    @Published private(set) var available = false
    private let access: () -> PreferenceAccess?
    private var observer: AnyCancellable?
    private var updating = false

    init(access: @escaping () -> PreferenceAccess?) {
        self.access = access
        reload()
        observer = NotificationCenter.default.publisher(for: .hohoPreferencesChanged)
            .sink { [weak self] _ in self?.reload() }
    }

    func reload() {
        guard !updating else { return }
        let records = access()?.preferences()
        available = records != nil
        entries = (records ?? []).sorted { ($0.key, $0.text) < ($1.key, $1.text) }
    }

    func filtered(_ search: String) -> [CandidatePreference] {
        let query = search.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return entries }
        return entries.filter {
            $0.key.localizedCaseInsensitiveContains(query) || $0.text.localizedCaseInsensitiveContains(query)
        }
    }

    static func code(_ input: String) -> String? {
        let value = input.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (1...64).contains(value.utf8.count), value.first != "-",
              value.utf8.allSatisfy({ (65...90).contains($0) || (97...122).contains($0) || $0 == 45 })
        else { return nil }
        return value.lowercased()
    }

    static func phrase(_ input: String) -> String? {
        let value = input.trimmingCharacters(in: .whitespacesAndNewlines)
        guard (1...128).contains(value.unicodeScalars.count),
              value.unicodeScalars.allSatisfy({
                  $0.properties.generalCategory != .control && !CharacterSet.newlines.contains($0)
              }) else { return nil }
        return value
    }

    /// Keep the original phrase. Only the suggested key loses accents and
    /// punctuation, matching the base spelling in data/scripts/languages.py.
    static func suggestedCode(for text: String) -> String? {
        guard let value = phrase(text) else { return nil }
        let folded = value.folding(
            options: [.caseInsensitive, .diacriticInsensitive, .widthInsensitive],
            locale: Locale(identifier: "en_US_POSIX"))
        var key = ""
        for letter in folded.unicodeScalars {
            switch letter {
            case "a"..."z": key.unicodeScalars.append(letter)
            case "ß": key += "ss"
            case "æ": key += "ae"
            case "œ": key += "oe"
            case "ø": key += "o"
            case "đ", "ð": key += "d"
            case "ł": key += "l"
            case "þ": key += "th"
            case "ı": key += "i"
            default:
                // Ignore separators. Never turn a mixed-script name into a
                // misleading partial code by dropping letters or numbers.
                guard CharacterSet.whitespaces.contains(letter)
                        || CharacterSet.punctuationCharacters.contains(letter) else { return nil }
            }
        }
        return code(key)
    }

    @discardableResult
    func store(key: String, text: String, action: PreferenceAction) -> Bool {
        guard action != .forget, let phrase = Self.phrase(text),
              let code = key.isEmpty ? Self.suggestedCode(for: phrase) : Self.code(key),
              let engine = access() else { return false }
        updating = true
        let accepted = engine.setPreference(key: code, text: phrase, action: action)
        updating = false
        if accepted { reload() }
        return accepted
    }

    func exportData() throws -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes]
        return try encoder.encode(entries)
    }
}

struct DictionarySettingsView: View {
    @ObservedObject var model: TypingSettingsModel
    @StateObject private var dictionary: PersonalDictionary
    @State private var shortcuts = false
    @State private var search = ""
    @State private var code = ""
    @State private var phrase = ""
    @State private var action: PreferenceAction = .chinese
    @State private var message: String?
    @FocusState private var field: Field?
    private enum Field { case code, phrase }

    init(model: TypingSettingsModel, showShortcuts: Bool = false) {
        self.model = model
        _shortcuts = State(initialValue: showShortcuts)
        _dictionary = StateObject(wrappedValue: PersonalDictionary { model.preferenceAccess })
    }

    private var actions: [(value: PreferenceAction, title: String)] {
        [PreferenceAction.always, .chinese, .boost, .lower].map { ($0, $0.title) }
    }

    private func input(
        _ title: String, _ value: Binding<String>, _ id: Field, prompt: String? = nil
    ) -> some View {
        let shape = RoundedRectangle(cornerRadius: Radius.control)
        return TextField(title, text: value, prompt: Text(verbatim: prompt ?? title))
            .textFieldStyle(.plain).font(.text(14))
            .focused($field, equals: id)
            .padding(.horizontal, 10).frame(height: 32)
            .overlay(shape.strokeBorder(field == id ? Role.focus : Role.ruleStrong, lineWidth: 1))
    }

    private var suggestion: String? {
        code.isEmpty ? PersonalDictionary.suggestedCode(for: phrase) : nil
    }

    private var valid: Bool {
        if code.isEmpty { return suggestion != nil }
        return PersonalDictionary.code(code) != nil && PersonalDictionary.phrase(phrase) != nil
    }

    private var guidance: String {
        if !code.isEmpty && PersonalDictionary.code(code) == nil {
            return S("dictionary.badCode", "輸入碼限 1 至 64 個英文字母，可在首字母後使用連字號。")
        }
        if !phrase.isEmpty && PersonalDictionary.phrase(phrase) == nil {
            return S("dictionary.badPhrase", "請輸入 1 至 128 個字元，不能換行或使用控制字元。")
        }
        if let suggestion {
            let format = S("dictionary.suggestedCode", "留空即可使用「%@」，也可自行輸入較短的碼。")
            return String(format: format, suggestion)
        }
        if code.isEmpty && !phrase.isEmpty {
            return S("dictionary.needsCode", "請為這個字詞填寫輸入碼。")
        }
        switch action {
        case .chinese:
            return S("dictionary.chinese", "連續輸入英文或日文時，該語言的候選仍可排在前面。")
        case .always:
            return S("dictionary.always", "混合輸入時，這個字詞優先於上文和自動學習。")
        default:
            return S("dictionary.rank", "調整候選字的先後次序，保留自動學習記錄。")
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Segmented(selection: $shortcuts, options: [
                (false, S("dictionary.entries", "自訂字詞")),
                (true, S("snippet.title", "快捷短語")),
            ])
            .padding(.top, 16)
            if shortcuts { QuickPhrasesView(model: model) }
            else { dictionaryContent }
        }
    }

    private var dictionaryContent: some View {
        VStack(alignment: .leading, spacing: 0) {
            if dictionary.available {
                HStack(spacing: 12) {
                    HStack(spacing: 8) {
                        Image(systemName: "magnifyingglass").foregroundStyle(Role.fgTertiary)
                        TextField(S("dictionary.search", "搜尋輸入碼或字詞"), text: $search)
                            .textFieldStyle(.plain).font(.text(14))
                        if !search.isEmpty {
                            Button { search = "" } label: { Image(systemName: "xmark.circle.fill") }
                                .buttonStyle(.plain).foregroundStyle(Role.fgSecondary)
                                .accessibilityLabel(S("dictionary.clearSearch", "清除搜尋"))
                        }
                    }
                    .padding(.horizontal, 10).frame(height: 32)
                    .background(RoundedRectangle(cornerRadius: Radius.control).fill(Role.raised))
                    Button(S("dictionary.export", "匯出字詞…"), action: export)
                        .buttonStyle(ActionButtonStyle()).disabled(dictionary.entries.isEmpty)
                }
                .padding(.top, 16)
                GroupLabel(title: S("dictionary.new", "新增字詞"))
                HStack(spacing: 10) {
                    input(S("dictionary.key", "輸入碼"), $code, .code, prompt: suggestion)
                        .frame(width: 120).onSubmit { field = .phrase }
                    input(S("dictionary.text", "字詞或短語"), $phrase, .phrase)
                        .onSubmit { if valid { add() } }
                    Select(selection: $action, options: actions)
                    Button(S("dictionary.add", "新增"), action: add)
                        .buttonStyle(ActionButtonStyle()).disabled(!valid)
                }
                .padding(.vertical, 8)
                Text(guidance).bodyStyle(13, color: Role.fgTertiary).fixedSize(horizontal: false, vertical: true)
                if let message {
                    Text(message).bodyStyle(13, color: Role.accentText).padding(.top, 6)
                }
                GroupLabel(title: S("dictionary.entries", "自訂字詞"))
                Text(S("dictionary.pin", "每個輸入碼只可置頂一個字詞。移除自訂會保留學習記錄。"))
                    .bodyStyle(13, color: Role.fgTertiary).fixedSize(horizontal: false, vertical: true)
                    .padding(.vertical, 6)
                Hairline()
                let entries = dictionary.filtered(search)
                if entries.isEmpty {
                    Text(dictionary.entries.isEmpty
                        ? S("dictionary.empty", "例如輸入 hi 和「我」，也可以在候選字上按右鍵加入。")
                        : S("dictionary.noMatch", "找不到符合的字詞。"))
                        .bodyStyle(14, color: Role.fgSecondary)
                        .frame(maxWidth: .infinity).padding(.vertical, 36)
                } else {
                    LazyVStack(spacing: 0) {
                        ForEach(entries, id: \.dictionaryID) { entry in
                            row(entry)
                            Hairline()
                        }
                    }
                }
            } else {
                Text(S("dictionary.unavailable", "暫時無法讀取個人字典。"))
                    .bodyStyle(14, color: Role.fgSecondary).padding(.top, 20)
            }
        }
        .onChange(of: model.available) { _ in dictionary.reload() }
    }

    private func row(_ entry: CandidatePreference) -> some View {
        HStack(spacing: 10) {
            Text(verbatim: entry.key)
                .font(.system(size: 14, design: .monospaced)).foregroundStyle(Role.accentText)
                .lineLimit(1).truncationMode(.middle).frame(width: 120, alignment: .leading)
                .help(entry.key)
            Text(verbatim: entry.text)
                .bodyStyle(15).lineLimit(2).frame(maxWidth: .infinity, alignment: .leading)
                .help(entry.text).textSelection(.enabled)
            Select(selection: Binding(get: { entry.action }, set: { update(entry, $0) }), options: actions)
            Button(S("dictionary.remove", "移除")) { update(entry, .reset) }
                .buttonStyle(ActionButtonStyle())
        }
        .padding(.vertical, 10)
    }

    private func update(_ entry: CandidatePreference, _ action: PreferenceAction) {
        message = dictionary.store(key: entry.key, text: entry.text, action: action)
            ? nil : S("dictionary.failed", "無法儲存變更，請再試一次。")
    }

    private func add() {
        guard dictionary.store(key: code, text: phrase, action: action) else {
            message = S("dictionary.failed", "無法儲存變更，請再試一次。")
            return
        }
        message = nil
        search = ""
        code = ""
        phrase = ""
        field = .code
    }

    private func export() {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.json]
        panel.nameFieldStringValue = S("dictionary.filename", "HoHo Type 個人字典") + ".json"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            try dictionary.exportData().write(to: url, options: .atomic)
            message = S("settings.export.done", "已匯出。")
        } catch {
            message = S("settings.export.failed", "無法寫入檔案，匯出失敗。")
        }
    }
}

private extension CandidatePreference {
    // Use the engine's byte identity for canonically equivalent Unicode spellings.
    var dictionaryID: Data { Data((key + "\0" + text).utf8) }
}
