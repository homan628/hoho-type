import AppKit
import SwiftUI

/// The parts of the settings window.
public enum SettingsSection: String, CaseIterable {
    /// The candidate window and the badge: the shell's own settings.
    case appearance
    /// Input methods, languages and candidate sources.
    case languages
    /// The engine's settings.
    case typing
    /// Whether and where to learn, and the learning file.
    case learning
    /// Explicit ranking choices and personal words.
    case dictionary
    /// The version and the data sources with their licences.
    case about
}

private func S(_ key: String, _ fallback: String) -> String { Strings.text(key, fallback) }

/// Keep the tabs in one place as the user changes sections. The live
/// preview belongs to Appearance, where the user can change it.
struct SettingsRootView: View {
    @ObservedObject var appearance: AppearanceModel
    @ObservedObject var typing: TypingSettingsModel
    let about: AboutInfo
    @State var section: SettingsSection
    var showShortcuts = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(S("settings.title", "設定")).displayStyle(21)
                Spacer(minLength: 16)
                TabBar(
                    selection: $section,
                    options: [
                        (SettingsSection.appearance, S("settings.section.appearance", "外觀")),
                        (.languages, S("settings.section.languages", "語言")),
                        (.typing, S("settings.section.typing", "打字")),
                        (.learning, S("settings.section.learning", "學習")),
                        (.dictionary, S("settings.section.dictionary", "個人字典")),
                        (.about, S("settings.section.about", "關於")),
                    ])
            }
            .padding(.leading, 24)
            .padding(.trailing, 16)
            .padding(.vertical, 10)
            Hairline()
            if section == .appearance {
                PreviewRepresentable(settings: appearance.settings)
                    .padding(.horizontal, 12)
                    .padding(.top, 12)
            }
            ScrollView {
                Group {
                    switch section {
                    case .appearance: AppearanceSettingsView(model: appearance)
                    case .languages: LanguageSettingsView(model: typing)
                    case .typing: TypingSettingsView(model: typing)
                    case .learning: LearningSettingsView(model: typing)
                    case .dictionary: DictionarySettingsView(model: typing, showShortcuts: showShortcuts)
                    case .about: AboutSettingsView(info: about)
                    }
                }
                .padding(.horizontal, 24)
                .padding(.top, 4)
                .padding(.bottom, 20)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .id(section)
        }
        .background(RoundedRectangle(cornerRadius: Radius.panel).fill(Role.bg))
        .overlay(RoundedRectangle(cornerRadius: Radius.panel).strokeBorder(Role.cardRing, lineWidth: 1))
        .padding(.horizontal, 12)
        .padding(.top, 8)
        .padding(.bottom, 12)
        // Drawn again from the top when the language changes, so every word
        // is read again.
        .id(appearance.settings.language)
        .background(Role.frame)
    }
}

/// The real candidate window and badge, drawn with the current settings.
struct PreviewRepresentable: NSViewRepresentable {
    let settings: AppearanceSettings

    func makeNSView(context: Context) -> PreviewCanvas {
        let canvas = PreviewCanvas(frame: .zero)
        canvas.settings = settings
        return canvas
    }

    func updateNSView(_ canvas: PreviewCanvas, context: Context) {
        if canvas.settings != settings { canvas.settings = settings }
    }

    @available(macOS 13.0, *)
    func sizeThatFits(_ proposal: ProposedViewSize, nsView canvas: PreviewCanvas, context: Context) -> CGSize? {
        // Fills the width it is offered; asked without a usable width, its own.
        if let width = proposal.width, width.isFinite, width > 0, canvas.minimumWidth != width {
            canvas.minimumWidth = width
        }
        return canvas.contentSize
    }
}

// MARK: - 外觀

struct AppearanceSettingsView: View {
    @ObservedObject var model: AppearanceModel

    private func binding<Value>(_ path: WritableKeyPath<AppearanceSettings, Value>) -> Binding<Value> {
        Binding(get: { model.settings[keyPath: path] }, set: { model.settings[keyPath: path] = $0 })
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingRow(title: S("settings.language", "介面語言")) {
                // Each language by its own name, whatever the window is in.
                Segmented(selection: binding(\.language), options: [
                    (InterfaceLanguage.system, S("settings.language.system", "跟隨系統")),
                    (.traditionalChinese, "繁體中文"),
                    (.english, "English"),
                    (.japanese, "日本語"),
                ])
            }
            SettingRow(title: S("settings.colorMode", "顏色模式")) {
                Segmented(selection: binding(\.colorMode), options: [
                    (ColorMode.system, S("settings.colorMode.system", "跟隨系統")),
                    (.light, S("settings.colorMode.light", "淺色")),
                    (.dark, S("settings.colorMode.dark", "深色")),
                ])
            }
            SettingRow(title: S("settings.arrangement", "排法")) {
                Segmented(selection: binding(\.arrangement), options: [
                    (CandidateArrangement.vertical, S("settings.arrangement.vertical", "直排")),
                    (.horizontal, S("settings.arrangement.horizontal", "橫排")),
                ])
            }
            SettingRow(title: S("settings.sourceLabels", "候選來源")) {
                Segmented(selection: binding(\.sourceLabels), options: [
                    (CandidateSourceLabels.full, S("settings.sourceLabels.full", "完整")),
                    (.compact, S("settings.sourceLabels.compact", "精簡")),
                    (.off, S("settings.sourceLabels.off", "關閉")),
                ])
            }
            SettingRow(title: S("settings.highlight", "選中的樣式")) {
                Segmented(selection: binding(\.highlight), options: [
                    (HighlightStyle.wash, S("settings.highlight.wash", "淡色底")),
                    (.solid, S("settings.highlight.solid", "實心")),
                ])
            }
            SettingRow(title: S("settings.color", "顏色"), detail: colorName) {
                ColorSwatches(model: model)
            }
            SettingRow(
                title: S("settings.badge", "模式標示"),
                detail: S("settings.badge.detail", "切換中文輸入法或全半形標點時顯示。"),
                divider: false
            ) {
                Segmented(selection: binding(\.badge), options: [
                    (BadgeStyle.tag, S("settings.badge.tag", "深色小標籤")),
                    (.card, S("settings.badge.card", "白卡")),
                    (.hidden, S("settings.badge.hidden", "不顯示")),
                ])
            }
        }
    }

    private var colorName: String {
        switch model.settings.color {
        case .preset(let preset): return ColorSwatches.name(of: preset)
        case .system: return S("settings.color.system", "系統強調色")
        case .custom: return S("settings.color.custom", "自訂") + " " + model.settings.customColor.hexString
        }
    }
}

/// The colours to pick from: the presets, the system's accent and the user's own.
struct ColorSwatches: View {
    @ObservedObject var model: AppearanceModel
    @State private var systemAccent = SystemAccent.current()

    static func name(of preset: ColorPreset) -> String {
        switch preset {
        case .blue: return S("settings.color.blue", "藍色")
        case .teal: return S("settings.color.teal", "青")
        case .green: return S("settings.color.green", "綠")
        case .purple: return S("settings.color.purple", "紫")
        case .pink: return S("settings.color.pink", "粉")
        case .orange: return S("settings.color.orange", "橙")
        case .red: return S("settings.color.red", "紅")
        case .ink: return S("settings.color.ink", "墨")
        }
    }

    var body: some View {
        HStack(spacing: 4) {
            ForEach(ColorPreset.allCases, id: \.self) { preset in
                Swatch(selected: model.settings.color == .preset(preset)) {
                    RoundedRectangle(cornerRadius: Radius.control).fill(Color(preset.base))
                } action: {
                    model.settings.color = .preset(preset)
                }
                .help(Self.name(of: preset))
            }
            Rectangle().fill(Role.rule).frame(width: 1, height: 20).padding(.horizontal, 4)
            Swatch(selected: model.settings.color == .system) {
                RoundedRectangle(cornerRadius: Radius.control).fill(Color(systemAccent))
                    .overlay(RoundedRectangle(cornerRadius: 1.5).fill(Color.white).frame(width: 6, height: 6))
            } action: {
                model.settings.color = .system
            }
            .help(S("settings.color.system", "系統強調色"))
            Swatch(selected: model.settings.color == .custom) {
                RoundedRectangle(cornerRadius: Radius.control)
                    .fill(AngularGradient(
                        colors: [.red, .yellow, .green, .cyan, .blue, .purple, .red], center: .center))
                    .overlay(
                        RoundedRectangle(cornerRadius: 3).fill(Color(model.settings.customColor))
                            .frame(width: 12, height: 12))
            } action: {
                ColorPanelBridge.shared.open(model: model)
            }
            .help(S("settings.color.custom", "自訂"))
        }
        .onReceive(NotificationCenter.default.publisher(for: NSColor.systemColorsDidChangeNotification)) { _ in
            systemAccent = SystemAccent.current()
        }
    }
}

/// A 22pt colour square; the chosen one has a ring.
private struct Swatch<Fill: View>: View {
    let selected: Bool
    @ViewBuilder let fill: () -> Fill
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            fill()
                .frame(width: 22, height: 22)
                .overlay(
                    RoundedRectangle(cornerRadius: Radius.control)
                        .strokeBorder(Color.black.opacity(0.08), lineWidth: 1))
                .padding(3)
                .overlay(
                    RoundedRectangle(cornerRadius: Radius.large)
                        .strokeBorder(selected ? Role.fg : (hovering ? Role.ruleStrong : .clear), lineWidth: 2))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// The system colour panel for the user's own colour; every change shows at once.
final class ColorPanelBridge: NSObject {
    static let shared = ColorPanelBridge()
    private weak var model: AppearanceModel?

    func open(model: AppearanceModel) {
        self.model = model
        let panel = NSColorPanel.shared
        panel.showsAlpha = false
        panel.isContinuous = true
        panel.color = model.settings.customColor.color()
        panel.setTarget(self)
        panel.setAction(#selector(changed(_:)))
        model.settings.color = .custom
        panel.makeKeyAndOrderFront(nil)
    }

    @objc func changed(_ sender: NSColorPanel) {
        guard let model, let color = RGB(sender.color) else { return }
        var settings = model.settings
        settings.customColor = color
        settings.color = .custom
        model.settings = settings
    }
}

/// Shared switches keep their text labels available to VoiceOver.
struct SettingsSwitch: View {
    let title: String
    var detail: String? = nil
    var divider = true
    @Binding var isOn: Bool

    var body: some View {
        SettingRow(title: title, detail: detail, divider: divider) {
            Toggle("", isOn: $isOn)
                .toggleStyle(SwitchStyle2B()).labelsHidden().accessibilityLabel(title)
        }
    }
}

// MARK: - 語言

struct LanguageSettingsView: View {
    @State private var showingWelcome = false
    @ObservedObject var model: TypingSettingsModel

    private func flag(_ key: String, _ path: KeyPath<TypingSettings, Bool>) -> Binding<Bool> {
        Binding(get: { model.values[keyPath: path] }, set: { model.set(key, $0) })
    }

    private func input(_ name: String) -> Binding<Bool> {
        Binding(get: { model.values.isEnabled(name) },
                set: { model.setInput(name, enabled: $0) })
    }

    static func readingName(_ name: String) -> String {
        switch name {
        case "quick": return S("settings.reading.quick", "速成")
        case "cangjie": return S("settings.reading.cangjie", "倉頡")
        case "jyutping": return S("settings.reading.jyutping", "粵拼")
        case "pinyin": return S("settings.reading.pinyin", "拼音")
        case "english": return S("settings.reading.english", "英文")
        case "en2zh": return S("settings.reading.en2zh", "英譯中")
        case "emoji": return S("settings.reading.emoji", "Emoji")
        case "japanese": return S("settings.reading.japanese", "日文")
        case "de": return S("settings.reading.de", "德文")
        case "fr": return S("settings.reading.fr", "法文")
        case "es": return S("settings.reading.es", "西班牙文")
        case "it": return S("settings.reading.it", "意大利文")
        case "ko": return S("settings.reading.ko", "韓文")
        case "brands": return S("settings.reading.brands", "品牌")
        case "people": return S("settings.reading.people", "人名")
        case "places": return S("settings.reading.places", "地名")
        default: return name
        }
    }

    private func choices(_ names: [String]) -> some View {
        LazyVGrid(
            columns: Array(repeating: GridItem(.flexible(), alignment: .leading), count: 4),
            alignment: .leading, spacing: 16
        ) {
            ForEach(names, id: \.self) { name in
                Toggle(Self.readingName(name), isOn: input(name)).toggleStyle(CheckboxStyle2B())
            }
        }
        .padding(.vertical, 14)
    }

    private var codeExample: String? {
        switch model.values.codeHint {
        case "quick": return "塵　速 ig"
        case "cangjie": return "塵　倉 ipg"
        case "both": return "塵　速 ig · 倉 ipg"
        default: return nil
        }
    }

    private var primaryDetail: String? {
        guard model.values.primary == "auto", let detected = model.values.primaryDetected else { return nil }
        if !model.values.availablePrimary.contains(detected) {
            return S("settings.primary.unknown", "尚未識別")
        }
        return String(format: S("settings.primary.detected", "已識別為%@"), Self.readingName(detected))
    }

    var body: some View {
        if !model.available {
            Text(S("settings.typing.unavailable", "無法啟動引擎，暫時無法更改設定。"))
                .bodyStyle(14, color: Role.fgSecondary)
                .padding(.top, 20)
        } else {
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    GroupLabel(title: S("settings.chineseMethods", "中文輸入法"))
                    Spacer()
                    Button(S("welcome.setup", "打字方式設定") + "…") { showingWelcome = true }
                        .buttonStyle(.plain).font(.text(14)).foregroundStyle(Role.link)
                        .sheet(isPresented: $showingWelcome) {
                            WelcomeView(initial: WelcomePreferences(model.values), editing: true,
                                        finish: { model.saveWelcome($0, gate: WelcomeGate(defaults: .standard)) },
                                        dismiss: { showingWelcome = false })
                                .frame(width: WelcomeWindow.size.width, height: WelcomeWindow.size.height)
                        }
                }
                choices(TypingSettings.chineseMethods)
                Hairline()
                SettingRow(title: S("settings.primary", "主要輸入法"), detail: primaryDetail) {
                    Select(selection: Binding(
                        get: { model.values.primary },
                        set: { model.set(TypingSettings.Key.primary, $0) }
                    ), options: model.values.availablePrimary.map { name in
                        (name, name == "auto" ? S("settings.primary.auto", "自動") : Self.readingName(name))
                    })
                    .disabled(model.values.availablePrimary.count == 1)
                }

                SettingRow(title: S("settings.homophones", "同音搜尋"),
                           detail: S("settings.homophones.how", "選中單字後按 Shift + Space 查看同音字，Esc 返回。")) {
                    Segmented(selection: Binding(
                        get: { model.values.homophones },
                        set: { model.set(TypingSettings.Key.homophones, $0) }
                    ), options: [
                        ("off", S("settings.sourceLabels.off", "關閉")),
                        ("jyutping", S("settings.homophones.cantonese", "粵語")),
                        ("pinyin", S("settings.homophones.mandarin", "普通話")),
                    ])
                }
                SettingRow(title: S("settings.codeHint", "碼提示"), detail: codeExample, divider: false) {
                    Segmented(selection: Binding(
                        get: { model.values.codeHint },
                        set: { model.set(TypingSettings.Key.codeHint, $0) }
                    ), options: [
                        ("off", S("settings.sourceLabels.off", "關閉")),
                        ("quick", Self.readingName("quick")),
                        ("cangjie", Self.readingName("cangjie")),
                        ("both", S("settings.codeHint.both", "兩者")),
                    ])
                }

                if model.values.isEnabled("jyutping") || model.values.isEnabled("pinyin") {
                    Hairline()
                    DisclosureGroup(S("settings.fuzzy", "寬鬆拼寫")) {
                        if model.values.isEnabled("jyutping") {
                            SettingsSwitch(
                                title: S("settings.fuzzy.jyutping", "寬鬆粵拼"),
                                detail: "leihou → 你好",
                                divider: model.values.isEnabled("pinyin"),
                                isOn: flag(TypingSettings.Key.fuzzyJyutping, \.fuzzyJyutping))
                        }
                        if model.values.isEnabled("pinyin") {
                            SettingsSwitch(
                                title: S("settings.fuzzy.pinyin", "模糊拼音"),
                                detail: "zh / z · ch / c · sh / s · en / eng",
                                divider: false,
                                isOn: flag(TypingSettings.Key.fuzzyPinyin, \.fuzzyPinyin))
                        }
                    }
                    .font(.text(15)).foregroundStyle(Role.fg)
                    .padding(.vertical, 14)
                }

                GroupLabel(title: S("settings.inputLanguages", "輸入語言"))
                choices(TypingSettings.inputLanguages)
                if model.values.isEnabled("ko") {
                    Text(S("settings.korean.example", "韓文可用兩套式鍵盤或羅馬字，例如 gksrmf → 한글。"))
                        .bodyStyle(13, color: Role.fgTertiary).padding(.bottom, 12)
                }
                if model.values.isEnabled("japanese") {
                    Hairline()
                    SettingsSwitch(
                        title: S("settings.contextJapanese", "連續輸入日文時優先顯示日文"),
                        detail: S("settings.contextJapanese.detail", "例如選取「日本語」後，輸入 ha 優先顯示「は」。"),
                        divider: false, isOn: flag(TypingSettings.Key.japaneseContextOrder, \.japaneseContextOrder))
                }
                if model.values.isEnabled("english") {
                    Hairline()
                    SettingsSwitch(
                        title: S("settings.contextEnglish", "連續輸入英文時優先顯示英文"),
                        detail: S("settings.contextEnglish.detail", "例如輸入 It is 後，輸入 a 優先顯示英文。"),
                        divider: false, isOn: flag(TypingSettings.Key.englishContextOrder, \.englishContextOrder))
                }

                GroupLabel(title: S("settings.otherCandidates", "其他候選"))
                choices(TypingSettings.suggestionGroups)
                if model.values.isEnabled("brands") {
                    Text(S("settings.brands.example", "省略空格和標點，例如 googlemaps → Google Maps。"))
                        .bodyStyle(13, color: Role.fgTertiary)
                }

                Hairline().padding(.top, 10)
                SettingsSwitch(
                    title: S("settings.compactCandidates", "精簡首頁候選"),
                    detail: S("settings.compactCandidates.detail", "中文詞語優先，較少用的外語變體移至後頁。"),
                    divider: false, isOn: flag(TypingSettings.Key.compactCandidates, \.compactCandidates))

                GroupLabel(title: S("settings.translation", "翻譯候選"))
                SettingRow(
                    title: S("settings.translation.show", "顯示方式"),
                    detail: S("settings.translation.shortcut", "選中候選後按 ⌃T 查看翻譯，Esc 返回。"),
                    divider: model.values.automaticTranslation
                ) {
                    Select(selection: Binding(
                        get: { model.values.translation == "off" ? "manual" : model.values.translation },
                        set: { model.set(TypingSettings.Key.translation, $0) }
                    ), options: [
                        ("follow", S("settings.translation.follow", "跟隨輸入語言")),
                        ("manual", S("settings.translation.manual", "只在按鍵時顯示")),
                    ], advanced: [
                        ("auto", S("settings.translation.auto", "中、英、日文")),
                        ("english", S("settings.translation.english", "中文及英文")),
                        ("japanese", S("settings.translation.japanese", "中文及日文")),
                    ])
                }
                if model.values.automaticTranslation {
                    SettingsSwitch(
                        title: S("settings.lookup", "英文查中文"),
                        detail: S("settings.lookup.example", "input → 輸入"),
                        divider: false, isOn: input("en2zh"))
                        .padding(.leading, 20)
                }
            }
        }
    }
}

// MARK: - 打字

struct TypingSettingsView: View {
    @ObservedObject var model: TypingSettingsModel

    private func word(_ key: String, _ path: KeyPath<TypingSettings, String>) -> Binding<String> {
        Binding(get: { model.values[keyPath: path] }, set: { model.set(key, $0) })
    }

    private func flag(_ key: String, _ path: KeyPath<TypingSettings, Bool>) -> Binding<Bool> {
        Binding(get: { model.values[keyPath: path] }, set: { model.set(key, $0) })
    }

    private var shiftDetail: String {
        let gesture = S("settings.shift.detail", "按住 Shift 不會切換模式。")
        guard model.values.homophones != "off" else { return gesture }
        return gesture + " " + S("settings.shift.homophones", "Shift + Space 查同音字。")
    }

    private func shiftSelect(_ key: String, _ path: KeyPath<TypingSettings, String>) -> some View {
        Select(selection: word(key, path), options: [
            ("english", S("settings.leftShift.english", "單按切換中英文")),
            ("double_english", S("settings.shift.doubleEnglish", "雙按切換中英文")),
            ("none", S("settings.shift.none", "不切換")),
        ], advanced: [
            ("next", S("settings.shift.next", "單按切換至下一個模式")),
        ])
    }

    private var pageDetail: String? {
        guard model.values.isEnabled("japanese") else { return nil }
        return model.values.pageKeys == "brackets"
            ? S("settings.pageKeys.brackets.detail", "按 - 輸入日文長音「ー」。")
            : S("settings.pageKeys.minus.detail", "使用此組翻頁鍵時無法輸入日文長音「ー」。")
    }

    var body: some View {
        if !model.available {
            Text(S("settings.typing.unavailable", "無法啟動引擎，暫時無法更改設定。"))
                .bodyStyle(14, color: Role.fgSecondary)
                .padding(.top, 20)
        } else {
            VStack(alignment: .leading, spacing: 0) {
                GroupLabel(title: S("settings.group.characters", "字形和標點"))
                SettingRow(
                    title: S("settings.script", "字形"),
                    detail: S("settings.script.shortcut", "按 ⌃⇧F 轉換選取文字，未選取時轉換本行至游標前的文字。")
                ) {
                    Segmented(selection: word(TypingSettings.Key.script, \.script), options: [
                        ("traditional", S("settings.script.traditional", "香港繁體")),
                        ("taiwan", S("settings.script.taiwan", "台灣繁體")),
                        ("simplified", S("settings.script.simplified", "簡體")),
                    ])
                }
                SettingRow(
                    title: S("settings.punctuation", "標點符號"),
                    detail: S("settings.punctuation.detail", "按 ⌃. 循環切換自動、半形、全形。")
                ) {
                    Segmented(selection: Binding(
                        get: { model.values.punctuationSelection },
                        set: { model.setPunctuation($0) }), options: widths)
                }

                if model.values.autoPunctuation && model.values.isEnabled("japanese") {
                    SettingRow(
                        title: S("settings.hanComma", "無法判斷語言時"),
                        detail: S("settings.hanComma.detail", "按 \\ 可直接輸入「、」。")
                    ) {
                        Segmented(selection: flag(TypingSettings.Key.preferJapaneseComma, \.preferJapaneseComma),
                                  options: [(false, "愛，"), (true, "愛、")])
                    }
                }

                SettingsSwitch(
                    title: S("settings.pairedPunctuation", "自動配對括號及引號"),
                    detail: S("settings.pairedPunctuation.detail", "選字後按 Tab 跳出，按 Esc 取消配對。"),
                    divider: false, isOn: flag(TypingSettings.Key.pairedPunctuation, \.pairedPunctuation))

                GroupLabel(title: S("settings.group.keys", "按鍵與模式切換"))
                SettingRow(title: S("settings.leftShift", "左 Shift")) {
                    shiftSelect(TypingSettings.Key.leftShift, \.leftShift)
                }
                SettingRow(title: S("settings.rightShift", "右 Shift"), detail: shiftDetail) {
                    shiftSelect(TypingSettings.Key.rightShift, \.rightShift)
                }
                if model.values.usesShiftCycle {
                    DisclosureGroup(S("settings.shiftCycle", "切換次序")) { shiftCycle }
                        .font(.text(15)).foregroundStyle(Role.fg)
                        .padding(.vertical, 12)
                    Hairline()
                }
                SettingsSwitch(
                    title: S("settings.backspaceTakesBack", "選字後按 ⌫ 重新選擇"),
                    detail: S("settings.reselect", "關閉此選項仍可按 ⌃⌫ 重新選字。"),
                    isOn: flag(TypingSettings.Key.backspaceTakesBack, \.backspaceTakesBack))
                SettingsSwitch(
                    title: S("settings.smartAlphanumeric", "保留英數組合"),
                    detail: S("settings.smartAlphanumeric.detail", "例如 iPhone 16、MP4 和 3pm。"),
                    isOn: flag(TypingSettings.Key.smartAlphanumeric, \.smartAlphanumeric))
                SettingsSwitch(
                    title: S("settings.typoCorrection", "中文錯碼建議"),
                    detail: S("settings.typoCorrection.detail", "漏按、按錯或打亂順序時，提供相近候選。"),
                    divider: false, isOn: flag(TypingSettings.Key.typoCorrection, \.typoCorrection))

                if model.values.isEnabled("english") { englishSettings }
                GroupLabel(title: S("settings.group.menu", "選單"))
                SettingRow(
                    title: S("settings.inlineCandidate", "在輸入位置預覽候選字"),
                    detail: S(
                        "settings.inlineCandidate.detail",
                        "按 Return 可直接輸入原來的字母。")
                ) {
                    Toggle("", isOn: flag(TypingSettings.Key.inlineCandidate, \.inlineCandidate))
                        .toggleStyle(SwitchStyle2B()).labelsHidden()
                }
                SettingRow(
                    title: S("settings.pageKeys", "翻頁"),
                    detail: pageDetail
                ) {
                    Segmented(selection: word(TypingSettings.Key.pageKeys, \.pageKeys), options: [
                        ("brackets", "[  ]"), ("minus_equal", "-  ="),
                    ])
                }

                if model.values.isEnabled("japanese") {
                    GroupLabel(title: S("settings.group.japanese", "日文"))
                    SettingRow(
                        title: S("settings.japaneseNumbers", "數字顯示順序"),
                        detail: S("settings.japaneseNumbers.detail", "例如輸入 yonjuugo 時，優先顯示「四十五」或「45」。"),
                        divider: false
                    ) {
                        Segmented(selection: word(TypingSettings.Key.japaneseNumbers, \.japaneseNumbers), options: [
                            ("kanji", S("settings.japaneseNumbers.kanji", "漢字優先")),
                            ("digits", S("settings.japaneseNumbers.digits", "數字優先")),
                        ])
                    }
                }
            }
        }
    }

    @ViewBuilder
    private var englishSettings: some View {
        GroupLabel(title: S("settings.group.english", "英文"))
        SettingRow(title: S("settings.englishSpace", "英文字之間的空格")) {
            Select(selection: word(TypingSettings.Key.englishSpace, \.englishSpace), options: [
                ("auto", S("settings.width.auto", "自動")),
                ("off", S("settings.englishSpace.off", "不加")),
            ], advanced: [
                ("shown", S("settings.englishSpace.shown", "先預覽，輸入下一個英文單詞時加入")),
                ("delayed", S("settings.englishSpace.delayed", "輸入下一個英文單詞時加入")),
            ])
        }
        SettingsSwitch(
            title: S("settings.autoCapital", "英文句首自動大寫"),
            isOn: flag(TypingSettings.Key.englishAutoCapital, \.englishAutoCapital))
        DisclosureGroup(S("settings.advancedEnglish", "進階英文設定")) {
            SettingsSwitch(
                title: S("settings.chineseEnglishSpace", "中英文之間加入空格"),
                detail: S("settings.chineseEnglishSpace.detail", "例如「我用 iPhone 打字」。"),
                isOn: flag(TypingSettings.Key.chineseEnglishSpace, \.chineseEnglishSpace))
            if model.values.englishSpace == "auto" {
                SettingsSwitch(
                    title: S("settings.browserSpaceLater", "在瀏覽器延後加入空格"),
                    detail: S("settings.browserSpaceLater.detail", "避免網址末尾出現多餘空格。"),
                    isOn: flag(TypingSettings.Key.browserSpaceLater, \.browserSpaceLater))
            }
            SettingsSwitch(
                title: S("settings.lineStartCapital", "行首視作句首"),
                divider: false, isOn: flag(TypingSettings.Key.capitalAtLineStart, \.capitalAtLineStart))
                .disabled(!model.values.englishAutoCapital)
        }
        .font(.text(15)).foregroundStyle(Role.fg).padding(.vertical, 12)
    }

    /// The names of the ways of typing a Shift key can go through.
    static func cycleName(_ name: String) -> String {
        switch name {
        case "mixed": return S("settings.cycle.mixed", "中文（混合輸入）")
        case "quick": return S("settings.cycle.quick", "速成")
        case "cangjie": return S("settings.cycle.cangjie", "倉頡")
        case "jyutping": return S("settings.cycle.jyutping", "粵拼")
        case "pinyin": return S("settings.cycle.pinyin", "拼音")
        case "direct": return S("settings.cycle.direct", "英文")
        default: return name
        }
    }

    /// The order a Shift key set to "next" goes through: each way of typing
    /// can move up or down or go; the others can be added at the end. Every
    /// change sends the whole list.
    private var shiftCycle: some View {
        let values = model.values
        let cycle = values.shiftCycle
        return VStack(alignment: .leading, spacing: 10) {
            VStack(spacing: 0) {
                ForEach(Array(cycle.enumerated()), id: \.element) { index, name in
                    HStack(spacing: 8) {
                        Text("\(index + 1)").font(.textMedium(13)).monospacedDigit()
                            .foregroundStyle(Role.fgTertiary)
                            .frame(width: 18, alignment: .leading)
                        Text(Self.cycleName(name)).font(.text(14)).foregroundStyle(Role.fg).lineLimit(1)
                        Spacer(minLength: 12)
                        Button("↑") { setCycle(values.shiftCycle(moving: name, by: -1)) }
                            .buttonStyle(ActionButtonStyle())
                            .disabled(index == 0)
                            .help(S("settings.shiftCycle.up", "上移"))
                            .accessibilityLabel(S("settings.shiftCycle.up", "上移"))
                        Button("↓") { setCycle(values.shiftCycle(moving: name, by: 1)) }
                            .buttonStyle(ActionButtonStyle())
                            .disabled(index == cycle.count - 1)
                            .help(S("settings.shiftCycle.down", "下移"))
                            .accessibilityLabel(S("settings.shiftCycle.down", "下移"))
                        Button(S("settings.shiftCycle.remove", "移除")) {
                            setCycle(values.shiftCycle(removing: name))
                        }
                        .buttonStyle(ActionButtonStyle())
                        .disabled(cycle.count <= 2)
                    }
                    .padding(.vertical, 6)
                }
            }
            Menu {
                ForEach(values.notInShiftCycle, id: \.self) { name in
                    Button(Self.cycleName(name)) { setCycle(values.shiftCycle(adding: name)) }
                }
            } label: {
                Text(S("settings.shiftCycle.add", "加入…"))
            }
            .menuStyle(.button)
            .buttonStyle(ActionButtonStyle())
            .menuIndicator(.hidden)
            .fixedSize()
            .disabled(values.notInShiftCycle.isEmpty)
        }
        .padding(.vertical, 12)
    }

    private func setCycle(_ list: [String]?) {
        guard let list else { return }
        model.set(TypingSettings.Key.shiftCycle, list)
    }

    private var widths: [(value: String, title: String)] {
        [
            ("auto", S("settings.width.auto", "自動")),
            ("half", S("settings.width.half", "半形")),
            ("full", S("settings.width.full", "全形")),
        ]
    }
}
