import SwiftUI

private func word(_ key: String, _ fallback: String) -> String { Strings.text(key, fallback) }

/// New users and existing users share this flow. Nothing is applied while moving
/// between steps; the settings sheet always starts with the user's own values.
struct WelcomeView: View {
    @State private var draft: WelcomePreferences
    @State private var second: Bool
    @State private var failed = false
    let editing: Bool
    let finish: (WelcomePreferences) -> Bool
    let dismiss: () -> Void

    init(initial: WelcomePreferences, secondPage: Bool = false, editing: Bool = false,
         finish: @escaping (WelcomePreferences) -> Bool, dismiss: @escaping () -> Void) {
        _draft = State(initialValue: initial)
        _second = State(initialValue: secondPage)
        self.editing = editing
        self.finish = finish
        self.dismiss = dismiss
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 9) {
                Text("中").font(.system(size: 15, weight: .semibold)).foregroundStyle(.white)
                    .frame(width: 28, height: 28)
                    .background(RoundedRectangle(cornerRadius: 7).fill(Role.blue))
                Text("HoHo Type").displayStyle(23)
                Spacer()
                Text(second ? "2 / 2" : "1 / 2").font(.textMedium(14))
                    .foregroundStyle(Role.fgSecondary).monospacedDigit()
                HStack(spacing: 5) {
                    Capsule().fill(Role.blue)
                    Capsule().fill(second ? Role.blue : Role.fill2)
                }.frame(width: 64, height: 4).accessibilityHidden(true)
            }.padding(.top, editing ? 24 : 34)
            Text(second ? word("welcome.style", "字形、標點和切換方式") : word("welcome.question", "你習慣怎樣打字？"))
                .font(.system(size: 25, weight: .semibold)).foregroundStyle(Role.fg)
                .padding(.top, 20).padding(.bottom, 7).accessibilityAddTraits(.isHeader)
            Text(second ? word("welcome.editLater", "日後可在「設定」更改這些選項。")
                 : word("welcome.mix", "可選多種輸入法。輸入同一組字母，就能看到不同語言的候選。"))
                .font(.text(14)).foregroundStyle(Role.fgSecondary)
                .fixedSize(horizontal: false, vertical: true).padding(.bottom, 17)
            ScrollView {
                Group {
                    if second { typing } else { languages }
                }.frame(maxWidth: .infinity, alignment: .leading).padding(.bottom, 10)
            }.id(second)
            if failed || !draft.hasInput {
                Text(failed ? word("welcome.error", "未能儲存設定，請再試一次。")
                     : word("welcome.required", "請至少選擇一種輸入法或語言。"))
                    .font(.text(14)).foregroundStyle(Role.danger).padding(.bottom, 8)
            }
            Hairline()
            HStack(spacing: 12) {
                Button(editing ? word("welcome.cancel", "取消") : word("welcome.skip", "略過")) { dismiss() }
                    .buttonStyle(.plain).foregroundStyle(Role.fgSecondary).keyboardShortcut(.cancelAction)
                Spacer()
                if second {
                    Button(word("welcome.back", "上一步")) {
                        second = false
                        failed = false
                    }.buttonStyle(ActionButtonStyle())
                }
                Button {
                    if !second { second = true }
                    else if finish(draft) { dismiss() }
                    else { failed = true }
                } label: {
                    HStack(spacing: 10) {
                        Text(second ? (editing ? word("welcome.save", "儲存") : word("welcome.start", "開始打字"))
                             : word("welcome.next", "下一步"))
                        if !second { Image(systemName: "arrow.right").font(.system(size: 13, weight: .medium)) }
                    }
                    .font(.textMedium(15)).padding(.horizontal, 18).frame(minWidth: 104, minHeight: 36)
                    .foregroundStyle(.white).background(RoundedRectangle(cornerRadius: 7).fill(Role.blue))
                    .opacity(draft.isValid ? 1 : 0.45).contentShape(Rectangle())
                }
                .keyboardShortcut(.defaultAction).buttonStyle(.plain).disabled(!draft.isValid)
            }.padding(.vertical, 18)
        }
        .padding(.horizontal, 32)
        .background(Role.bg)
    }

    private func input(_ key: String) -> Binding<Bool> {
        Binding(get: { draft.isEnabled(key) }, set: { draft.setInput(key, enabled: $0) })
    }

    private func group(_ title: String) -> some View {
        Text(title).font(.system(size: 14, weight: .medium)).foregroundStyle(Role.fg)
    }

    private func options(_ keys: [String]) -> some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), alignment: .leading), count: 4),
                  alignment: .leading, spacing: 13) {
            ForEach(keys, id: \.self) { key in
                Toggle(LanguageSettingsView.readingName(key), isOn: input(key))
                    .toggleStyle(CheckboxStyle2B())
            }
        }
    }

    private var languages: some View {
        VStack(alignment: .leading, spacing: 0) {
            group(word("settings.chineseMethods", "中文輸入法")).padding(.bottom, 10)
            HStack(spacing: 9) {
                ForEach(TypingSettings.chineseMethods, id: \.self) { key in
                    let enabled = draft.isEnabled(key)
                    let title = LanguageSettingsView.readingName(key)
                    let code = ["quick": "hi", "cangjie": "hqi", "jyutping": "ngo", "pinyin": "wo"][key] ?? key
                    Button {
                        draft.setInput(key, enabled: !enabled)
                    } label: {
                        VStack(alignment: .leading, spacing: 8) {
                            HStack(spacing: 4) {
                                Text(title).font(.system(size: 15, weight: .medium)).lineLimit(1)
                                Spacer(minLength: 0)
                                Image(systemName: enabled ? "checkmark.circle.fill" : "circle")
                                    .font(.system(size: 15)).foregroundStyle(enabled ? Role.blue : Role.ruleStrong)
                            }
                            Text(code + "  →  我").font(.system(size: 13, design: .monospaced))
                        }
                        .padding(.horizontal, 12).frame(maxWidth: .infinity, minHeight: 70)
                        .foregroundStyle(enabled ? Role.accentText : Role.fgSecondary)
                        .background(RoundedRectangle(cornerRadius: 9).fill(enabled ? Role.wash : Role.bg))
                        .overlay(RoundedRectangle(cornerRadius: 9).strokeBorder(
                            enabled ? Role.blue : Role.rule, lineWidth: 1))
                        .contentShape(Rectangle())
                    }.buttonStyle(.plain).accessibilityLabel(title).accessibilityAddTraits(enabled ? .isSelected : [])
                }
            }
            HStack {
                Text(word("settings.primary", "主要輸入法")).font(.text(14)).foregroundStyle(Role.fgSecondary)
                Spacer()
                Select(selection: $draft.primary, options: draft.availablePrimary.map {
                    ($0, $0 == "auto" ? word("settings.primary.auto", "自動") : LanguageSettingsView.readingName($0))
                }).disabled(draft.availablePrimary.count == 1)
            }.padding(.vertical, 12)
            Hairline()
            HStack(spacing: 16) {
                group(word("welcome.languages", "混打語言"))
                Spacer()
                Button(word("welcome.only", "只用中文")) { draft.useChineseOnly() }
                Button(word("welcome.both", "中英混打")) { draft.useChineseAndEnglish() }
            }.buttonStyle(.plain).font(.text(13)).foregroundStyle(Role.link).padding(.vertical, 14)
            options(TypingSettings.inputLanguages)
            Hairline().padding(.top, 17)
            group(word("settings.otherCandidates", "其他候選")).padding(.vertical, 13)
            options(TypingSettings.suggestionGroups)
        }
    }

    private func shift(_ selection: Binding<String>) -> some View {
        Select(selection: selection, options: [
            ("english", word("settings.leftShift.english", "單按切換中英文")),
            ("double_english", word("settings.shift.doubleEnglish", "雙按切換中英文")),
            ("none", word("settings.shift.none", "不切換"))
        ], advanced: [("next", word("settings.shift.next", "單按切換至下一個模式"))])
    }

    private var typing: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingRow(title: word("settings.script", "字形")) {
                Segmented(selection: $draft.script, options: [
                    ("traditional", word("settings.script.traditional", "香港繁體")),
                    ("taiwan", word("settings.script.taiwan", "台灣繁體")),
                    ("simplified", word("settings.script.simplified", "簡體"))
                ])
            }
            SettingRow(title: word("settings.punctuation", "標點符號")) {
                Segmented(selection: $draft.punctuation, options: [
                    ("auto", word("settings.width.auto", "自動")),
                    ("half", word("settings.width.half", "半形")),
                    ("full", word("settings.width.full", "全形"))
                ])
            }
            HStack(spacing: 14) {
                Image(systemName: "text.cursor").foregroundStyle(Role.link)
                let term = draft.script == "taiwan" ? "軟體" : draft.script == "simplified" ? "软件" : "軟件"
                Text(term + (draft.punctuation == "half" ? "," : "，")).font(.system(size: 17))
                Text("Hello" + (draft.punctuation == "full" ? "，" : ",")).font(.system(size: 17))
            }
            .foregroundStyle(Role.accentText).padding(.horizontal, 15)
            .frame(maxWidth: .infinity, minHeight: 46, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 8).fill(Role.wash)).padding(.vertical, 10)
            SettingRow(title: word("settings.leftShift", "左 Shift")) { shift($draft.leftShift) }
            SettingRow(title: word("settings.rightShift", "右 Shift"), divider: false) { shift($draft.rightShift) }
            Text(word("settings.shift.detail", "按住 Shift 不會切換模式。"))
                .font(.text(14)).foregroundStyle(Role.fgSecondary).padding(.top, 4)
        }
    }
}
