import AppKit
import XCTest

@testable import HohoTypeKit

/// All candidates on one line.
final class HorizontalLayoutTests: XCTestCase {
    /// Every character is 10 wide; the highlighted candidate 12.
    private func measure(_ string: String, _ role: CandidateTextRole) -> CGSize {
        let width: CGFloat = role == .selectedText ? 12 : 10
        let height: CGFloat = role == .text || role == .selectedText ? 20 : 12
        return CGSize(width: CGFloat(string.count) * width, height: height)
    }

    private let metrics = CandidateMetrics()

    private func layout(_ list: CandidateList) -> CandidateLayout {
        CandidateLayout.compute(list: list, arrangement: .horizontal, metrics: metrics, measure: measure)
    }

    private let items: [EngineReply.Candidate] = [
        .init(label: "1", text: "係", note: "粵拼"), .init(label: "2", text: "はい", note: "日文"),
        .init(label: "3", text: "high"),
    ]

    func testCandidatesSitSideBySideOnOneLine() {
        let result = layout(CandidateList(items: items))
        XCTAssertEqual(result.arrangement, .horizontal)
        XCTAssertEqual(result.rows.count, 3)
        XCTAssertEqual(result.rows[0].frame.minX, metrics.inset)
        for row in result.rows {
            XCTAssertEqual(row.frame.minY, metrics.inset)
            XCTAssertEqual(row.frame.height, metrics.lineRowHeight)
        }
        for index in 1..<result.rows.count {
            XCTAssertEqual(result.rows[index].frame.minX, result.rows[index - 1].frame.maxX + metrics.lineItemGap)
        }
        XCTAssertEqual(result.size.height, 2 * metrics.inset + metrics.lineRowHeight)
        XCTAssertEqual(result.size.width, result.rows[2].frame.maxX + metrics.inset)
        XCTAssertNil(result.rule)
        XCTAssertNil(result.footer)
    }

    func testNumberCandidateAndNoteFollowEachOther() throws {
        let result = layout(CandidateList(items: items))
        let row = result.rows[0]
        let note = try XCTUnwrap(row.note)
        XCTAssertEqual(row.label.minX, row.frame.minX + metrics.lineRowPaddingLeading)
        XCTAssertEqual(row.label.width, metrics.labelWidth)
        XCTAssertEqual(row.text.minX, row.label.maxX + metrics.lineGap)
        XCTAssertEqual(note.minX, row.text.maxX + metrics.lineGap)
        XCTAssertEqual(note.width, 20)
        XCTAssertEqual(row.frame.maxX, note.maxX + metrics.lineRowPaddingTrailing)
        // Without a note the row ends after the candidate.
        let last = result.rows[2]
        XCTAssertNil(last.note)
        XCTAssertEqual(last.frame.maxX, last.text.maxX + metrics.lineRowPaddingTrailing)
        XCTAssertEqual(last.text.width, 40)
    }

    func testEverythingIsCentredOnTheLine() {
        let result = layout(CandidateList(items: items, page: 0, pageCount: 2, input: "hai"))
        let midY = metrics.inset + metrics.lineRowHeight / 2
        for row in result.rows {
            XCTAssertEqual(row.text.midY, midY, accuracy: 0.5)
            XCTAssertEqual(row.label.midY, midY, accuracy: 0.5)
            if let note = row.note { XCTAssertEqual(note.midY, midY, accuracy: 0.5) }
        }
        XCTAssertEqual(result.rule?.midY ?? 0, midY, accuracy: 0.5)
        XCTAssertEqual(result.footer?.midY ?? 0, midY, accuracy: 0.5)
        XCTAssertEqual(result.input?.midY ?? 0, midY, accuracy: 0.5)
    }

    func testThePageComesAfterARule() throws {
        let result = layout(CandidateList(items: items, page: 0, pageCount: 5))
        let rule = try XCTUnwrap(result.rule)
        let page = try XCTUnwrap(result.footer)
        XCTAssertEqual(rule.minX, result.rows[2].frame.maxX + metrics.lineItemGap + metrics.linePageMargin)
        XCTAssertEqual(rule.width, 1)
        XCTAssertEqual(rule.height, metrics.lineRuleHeight)
        XCTAssertEqual(page.minX, rule.maxX + metrics.linePagePadding)
        XCTAssertEqual(page.width, 50, "1 / 5")
        XCTAssertEqual(result.size.width, page.maxX + metrics.linePageTrailing + metrics.inset)
        XCTAssertNil(result.input)
    }

    func testTheLettersComeBeforeThePage() throws {
        let result = layout(CandidateList(items: items, page: 0, pageCount: 2, input: "hai"))
        let rule = try XCTUnwrap(result.rule)
        let letters = try XCTUnwrap(result.input)
        let page = try XCTUnwrap(result.footer)
        XCTAssertEqual(letters.minX, rule.maxX + metrics.linePagePadding)
        XCTAssertEqual(letters.width, 30)
        XCTAssertEqual(page.minX, letters.maxX + metrics.footerItemGap)
        XCTAssertEqual(result.size.width, page.maxX + metrics.linePageTrailing + metrics.inset)
    }

    func testTheLettersOnOnePageStillHaveTheirRule() throws {
        let result = layout(CandidateList(items: items, input: "hai"))
        let rule = try XCTUnwrap(result.rule)
        let letters = try XCTUnwrap(result.input)
        XCTAssertNil(result.footer)
        XCTAssertEqual(letters.minX, rule.maxX + metrics.linePagePadding)
        XCTAssertEqual(result.size.width, letters.maxX + metrics.linePageTrailing + metrics.inset)
    }

    func testTheHighlightedCandidateIsMeasuredInItsOwnWeight() {
        let list = CandidateList(items: items, highlighted: 1)
        let result = layout(list)
        XCTAssertEqual(result.rows[1].text.width, 24, "はい at 12 per character")
        XCTAssertEqual(result.rows[0].text.width, 10)
    }

    func testLongCandidatesAreCapped() {
        let result = layout(CandidateList(items: [.init(label: "1", text: String(repeating: "長", count: 60))]))
        XCTAssertEqual(result.rows[0].text.width, metrics.lineMaximumTextWidth)
    }

    func testClickFindsTheCandidate() {
        let result = layout(CandidateList(items: items))
        let second = result.rows[1].frame
        XCTAssertEqual(result.rowIndex(at: CGPoint(x: second.midX, y: second.midY)), 1)
        XCTAssertEqual(result.rowIndex(at: CGPoint(x: result.rows[0].frame.minX + 1, y: second.midY)), 0)
        XCTAssertNil(result.rowIndex(at: CGPoint(x: second.midX, y: 1)))
    }

    func testTheViewFollowsTheSetting() {
        let view = CandidateView()
        let list = CandidateList(items: items, highlighted: 0, page: 0, pageCount: 3)
        let tall = view.update(list)
        view.settings = AppearanceSettings(arrangement: .horizontal)
        XCTAssertEqual(view.layout.arrangement, .horizontal)
        XCTAssertEqual(view.frame.height, 2 * metrics.inset + metrics.lineRowHeight)
        XCTAssertGreaterThan(view.frame.width, tall.width)
        XCTAssertEqual(view.list, list, "the same list is laid out again")
    }
}

/// The colours made from one base colour.
final class ColorTests: XCTestCase {
    func testContrastAndLuminanceFollowWCAG() {
        XCTAssertEqual(RGB.white.contrast(with: .black), 21, accuracy: 0.001)
        XCTAssertEqual(RGB(hex: 0x777777).contrast(with: .white), 4.48, accuracy: 0.01)
        XCTAssertEqual(RGB(hexString: "#196db6"), RGB(hex: 0x196DB6))
        XCTAssertEqual(RGB(hex: 0x0E0F11).hexString, "#0E0F11")
        XCTAssertNil(RGB(hexString: "blue"))
        XCTAssertNil(RGB(hexString: "#12345"))
    }

    func testTwoBlueIsExactlyTheDesignSystem() {
        let light = AccentColors.resolve(.preset(.blue), custom: .black, systemAccent: .black, dark: false)
        XCTAssertEqual(light.wash.hexString, "#E8F1FA")
        XCTAssertEqual(light.accentInk.hexString, "#12548D")
        XCTAssertEqual(light.pick.hexString, "#196DB6")
        XCTAssertEqual(light.solid.hexString, "#196DB6")
        XCTAssertEqual(light.onSolid, .white)
        let dark = AccentColors.resolve(.preset(.blue), custom: .black, systemAccent: .black, dark: true)
        XCTAssertEqual(dark.wash.hexString, "#0F2234")
        XCTAssertEqual(dark.accentInk.hexString, "#A3CFF5")
        XCTAssertEqual(dark.pick.hexString, "#5AA7EA")
        XCTAssertEqual(dark.solid.hexString, "#1D6FB8")
        XCTAssertEqual(dark.onSolid, .white)
    }

    func testTheSurfacesAreTheDesignSystems() {
        XCTAssertEqual(SurfaceColors.light.surface.hexString, "#FFFFFF")
        XCTAssertEqual(SurfaceColors.dark.surface.hexString, "#1B1E23")
        XCTAssertEqual(SurfaceColors.light.ink3.hexString, "#676C75")
        XCTAssertEqual(SurfaceColors.dark.ink3.hexString, "#8B929C")
        XCTAssertEqual(SurfaceColors.light.rule.hexString, "#E3E5E8")
        XCTAssertEqual(SurfaceColors.dark.rule.hexString, "#23272D")
        XCTAssertEqual(SurfaceColors.light.tipBackground.hexString, "#0E0F11")
        XCTAssertEqual(SurfaceColors.dark.tipBackground.hexString, "#F1F3F5")
    }

    func testEveryPresetReadsOnItsWashInBothModes() {
        for preset in ColorPreset.allCases {
            for dark in [false, true] {
                let colors = AccentColors.resolve(.preset(preset), custom: .black, systemAccent: .black, dark: dark)
                let what = "\(preset) \(dark ? "dark" : "light")"
                XCTAssertGreaterThanOrEqual(colors.accentInk.contrast(with: colors.wash), 4.5, what)
                XCTAssertGreaterThanOrEqual(colors.pick.contrast(with: colors.wash), 3, what)
                XCTAssertGreaterThanOrEqual(
                    colors.onSolid.contrast(with: colors.solid), 4.5, "\(what): text on the solid fill")
                XCTAssertGreaterThanOrEqual(
                    colors.wash.distance(to: SurfaceColors.of(dark: dark).surface), 18,
                    "\(what): the wash shows on the card")
            }
        }
    }

    func testPresetsKeepWhiteTextOnTheSolidFill() {
        for preset in ColorPreset.allCases {
            for dark in [false, true] {
                let colors = AccentColors.resolve(.preset(preset), custom: .black, systemAccent: .black, dark: dark)
                XCTAssertEqual(colors.onSolid, .white, "\(preset) \(dark ? "dark" : "light")")
            }
        }
    }

    func testTheDerivationFollowsTheRecipe() {
        let base = ColorPreset.green.base
        let light = AccentColors.derived(from: base, dark: false)
        XCTAssertEqual(light.solid, base)
        XCTAssertEqual(light.wash, RGB.white.mixed(with: base, 0.10))
        XCTAssertEqual(light.accentInk, base.mixed(with: .black, 0.25))
        let dark = AccentColors.derived(from: base, dark: true)
        XCTAssertEqual(dark.wash, SurfaceColors.dark.surface.mixed(with: base, 0.20))
        XCTAssertEqual(dark.accentInk, base.mixed(with: .white, 0.60))
        XCTAssertGreaterThan(dark.solid.luminance, base.luminance, "slightly lighter in dark mode")
        XCTAssertGreaterThan(dark.pick.luminance, base.luminance)
    }

    func testTextOnTheSolidFillIsWhiteOrInkWhicheverReadsBetter() {
        XCTAssertEqual(AccentColors.textColor(on: RGB(hex: 0xFFD60A), dark: false), SurfaceColors.light.ink)
        XCTAssertEqual(AccentColors.textColor(on: RGB(hex: 0x1B2A4A), dark: false), .white)
        let yellow = AccentColors.derived(from: RGB(hex: 0xFFD60A), dark: true)
        XCTAssertEqual(yellow.onSolid, SurfaceColors.light.ink)
    }

    func testAnyCustomColourStillReads() {
        let hard: [UInt32] = [0xFFFFFF, 0x000000, 0xFFD60A, 0x808080, 0x00FFFF, 0x1B1E23, 0xFF00FF, 0x30D158]
        for hex in hard {
            for dark in [false, true] {
                let colors = AccentColors.resolve(.custom, custom: RGB(hex: hex), systemAccent: .black, dark: dark)
                let what = String(format: "#%06X %@", hex, dark ? "dark" : "light")
                XCTAssertGreaterThanOrEqual(colors.accentInk.contrast(with: colors.wash), 4.5, what)
                XCTAssertGreaterThanOrEqual(colors.pick.contrast(with: colors.wash), 3, what)
                XCTAssertGreaterThanOrEqual(
                    colors.wash.distance(to: SurfaceColors.of(dark: dark).surface), 18, what)
                XCTAssertGreaterThanOrEqual(
                    colors.solid.distance(to: SurfaceColors.of(dark: dark).surface), 36, what)
                XCTAssertGreaterThanOrEqual(colors.onSolid.contrast(with: colors.solid), 3, what)
            }
        }
    }

    func testTheSystemChoiceUsesTheSystemAccent() {
        let accent = RGB(hex: 0x30A14E)
        XCTAssertEqual(
            AccentColors.resolve(.system, custom: .black, systemAccent: accent, dark: false),
            AccentColors.derived(from: accent, dark: false))
        let settings = AppearanceSettings(color: .custom, customColor: accent)
        XCTAssertEqual(
            CandidatePalette(settings: settings, dark: true, systemAccent: .black).accent,
            AccentColors.derived(from: accent, dark: true))
    }
}

/// Where the appearance settings are kept and how a change gets around.
final class AppearanceStoreTests: XCTestCase {
    func testDefaultsAreOptionAWithTheDarkTag() {
        let settings = AppearanceSettings()
        XCTAssertEqual(settings.colorMode, .system)
        XCTAssertEqual(settings.arrangement, .vertical)
        XCTAssertEqual(settings.highlight, .wash)
        XCTAssertEqual(settings.color, .preset(.blue))
        XCTAssertEqual(settings.badge, .tag)
        XCTAssertEqual(settings.language, .system)
        XCTAssertEqual(AppearanceSettings(stored: [:]), settings)
    }

    func testEveryChoiceSurvivesTheStoredForm() {
        let samples = [
            AppearanceSettings(
                colorMode: .dark, arrangement: .horizontal, highlight: .solid, color: .preset(.pink),
                customColor: RGB(hex: 0x123456), badge: .card),
            AppearanceSettings(colorMode: .light, color: .system, badge: .hidden),
            AppearanceSettings(color: .custom, customColor: RGB(hex: 0xABCDEF)),
        ] + InterfaceLanguage.allCases.map { AppearanceSettings(language: $0) }
        for settings in samples {
            XCTAssertEqual(AppearanceSettings(stored: settings.stored), settings)
        }
        for preset in ColorPreset.allCases {
            let settings = AppearanceSettings(color: .preset(preset))
            XCTAssertEqual(AppearanceSettings(stored: settings.stored), settings)
        }
    }

    func testUnknownValuesFallBackOneByOne() {
        let settings = AppearanceSettings(stored: [
            AppearanceSettings.Key.colorMode: "sepia", AppearanceSettings.Key.arrangement: "horizontal",
            AppearanceSettings.Key.color: "chartreuse", AppearanceSettings.Key.customColor: "#nothex",
            AppearanceSettings.Key.badge: "card",
        ])
        XCTAssertEqual(settings.colorMode, .system)
        XCTAssertEqual(settings.arrangement, .horizontal)
        XCTAssertEqual(settings.color, .preset(.blue))
        XCTAssertEqual(settings.customColor, AppearanceSettings().customColor)
        XCTAssertEqual(settings.badge, .card)
    }

    func testUserDefaultsKeepThem() throws {
        let suite = "hoho-tests-\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let store = DefaultsAppearanceStore(defaults: defaults)
        XCTAssertEqual(store.load(), AppearanceSettings())
        let settings = AppearanceSettings(
            colorMode: .dark, arrangement: .horizontal, highlight: .solid, color: .custom,
            customColor: RGB(hex: 0x6E4BC4), badge: .card)
        store.save(settings)
        XCTAssertEqual(DefaultsAppearanceStore(defaults: defaults).load(), settings)
        XCTAssertEqual(defaults.string(forKey: "appearance.color"), "custom")
        XCTAssertEqual(defaults.string(forKey: "appearance.customColor"), "#6E4BC4")
    }

    func testOutsideTheInputMethodNothingIsWrittenToUserDefaults() {
        XCTAssertTrue(AppearanceModel.defaultStore() is MemoryAppearanceStore)
        XCTAssertTrue(AppContext.shared.appearance.settings == AppContext.shared.appearance.settings)
    }

    func testAChangeIsSavedAndToldOnce() {
        let store = MemoryAppearanceStore(AppearanceSettings(badge: .card))
        let model = AppearanceModel(store: store)
        XCTAssertEqual(model.settings.badge, .card, "read from the store")
        var heard: [AppearanceSettings] = []
        let token = model.observe { heard.append($0) }
        model.settings.highlight = .solid
        XCTAssertEqual(store.saved.highlight, .solid)
        XCTAssertEqual(heard.map(\.highlight), [.solid])
        model.settings.highlight = .solid
        XCTAssertEqual(store.saveCount, 1, "the same value is not saved again")
        model.removeObserver(token)
        model.settings.badge = .tag
        XCTAssertEqual(heard.count, 1)
    }

    func testTheWindowsFollowAChangeAtOnce() {
        let model = AppearanceModel(store: MemoryAppearanceStore())
        let candidates = CandidatePanel(appearance: model)
        let status = StatusPanel(appearance: model)
        model.settings.arrangement = .horizontal
        model.settings.color = .preset(.green)
        XCTAssertEqual(candidates.view.settings.arrangement, .horizontal)
        XCTAssertEqual(candidates.view.settings.color, .preset(.green))
        model.settings.badge = .card
        XCTAssertEqual(status.view.settings.badge, .card)
    }

    func testNoBadgeShowsNothing() {
        let model = AppearanceModel(store: MemoryAppearanceStore(AppearanceSettings(badge: .hidden)))
        let status = StatusPanel(appearance: model)
        status.show(TypingState(mode: .english, punctuation: .half), near: NSRect(x: 10, y: 10, width: 1, height: 18))
        XCTAssertNil(status.panel, "no window is made")
    }

    func testTheColorModeSetsTheViewsAppearance() {
        let view = CandidateView()
        view.settings = AppearanceSettings(colorMode: .dark)
        XCTAssertTrue(view.isDark)
        XCTAssertTrue(view.palette.dark)
        view.settings = AppearanceSettings(colorMode: .light)
        XCTAssertFalse(view.isDark)
        XCTAssertEqual(view.palette.surfaces, .light)
        view.settings = AppearanceSettings(colorMode: .system)
        XCTAssertNil(view.appearance)
    }
}

/// The engine settings the settings window shows and changes.
final class TypingSettingsTests: XCTestCase {
    func testMissingKeysGetTheHeadersDefaults() {
        let values = TypingSettings(engine: ["punctuation": "full", "stub": true])
        XCTAssertEqual(values.punctuation, "full")
        XCTAssertEqual(values.script, "traditional")
        XCTAssertEqual(values.englishSpace, "auto")
        XCTAssertFalse(values.backspaceTakesBack)
        XCTAssertEqual(values.leftShift, "none")
        XCTAssertEqual(values.rightShift, "none")
        XCTAssertEqual(values.shiftCycle, ["mixed", "direct"])
        XCTAssertTrue(values.englishAutoCapital)
        XCTAssertEqual(values.translation, "follow")
        XCTAssertEqual(values.primary, "auto")
        XCTAssertNil(values.primaryDetected)
        XCTAssertEqual(values.pageKeys, "brackets")
        XCTAssertEqual(values.japaneseNumbers, "kanji")
        XCTAssertEqual(values.readings.count, 8)
        XCTAssertTrue(values.readings.values.allSatisfy { $0 })
    }

    func testContextOrderOnlyWritesItsOwnSettingAndPersists() {
        XCTAssertTrue(TypingSettings().japaneseContextOrder)
        XCTAssertTrue(TypingSettings().englishContextOrder)
        let engine = MemoryEngineSettings(["context_order": false, "primary": "quick", "pin_after": 2])
        let model = TypingSettingsModel { engine }
        XCTAssertFalse(model.values.japaneseContextOrder)
        XCTAssertFalse(model.values.englishContextOrder)
        XCTAssertTrue(model.set(TypingSettings.Key.japaneseContextOrder, true))
        XCTAssertEqual(engine.writes.count, 1)
        XCTAssertEqual(engine.writes.first as? [String: Bool], ["japanese_context_order": true])
        model.reload()
        XCTAssertTrue(model.values.japaneseContextOrder)
        XCTAssertFalse(model.values.englishContextOrder)
        XCTAssertTrue(model.set(TypingSettings.Key.englishContextOrder, true))
        XCTAssertEqual(engine.writes.last as? [String: Bool], ["english_context_order": true])
        XCTAssertTrue(model.values.englishContextOrder)
        XCTAssertEqual(model.values.primary, "quick")
        XCTAssertEqual(model.values.pinAfter, 2)
        engine.accepts = false
        XCTAssertFalse(model.set(TypingSettings.Key.japaneseContextOrder, false))
        XCTAssertTrue(model.values.japaneseContextOrder)
    }

    func testLearningThresholdsIncludeTwoAndPreserveCustomValues() {
        let options = LearningSettingsView.times(4, never: "Off")
        XCTAssertEqual(options.map(\.value), [0, 2, 3, 4, 6, 10])
        XCTAssertEqual(options.first?.title, "Off")
        let engine = MemoryEngineSettings(["pin_after": 2, "lock_after": 3])
        let model = TypingSettingsModel { engine }
        let view = LearningSettingsView(model: model)
        XCTAssertTrue(view.lockDetail?.contains("5") == true)
        XCTAssertTrue(view.lockDetail?.contains("10") == true)
        model.set(TypingSettings.Key.lockAfter, 0)
        XCTAssertNil(view.lockDetail)
        model.set(TypingSettings.Key.lockAfter, 3)
        model.set(TypingSettings.Key.pinAfter, 0)
        XCTAssertNil(view.lockDetail)
    }

    func testLearningCanBeTurnedOffAndAppsListed() {
        let defaults = TypingSettings()
        XCTAssertTrue(defaults.learning)
        XCTAssertEqual(defaults.noLearningApps, TypingSettings.defaultNoLearningApps)
        let values = TypingSettings(engine: ["learning": false, "no_learning_apps": ["com.apple.Terminal"]])
        XCTAssertFalse(values.learning)
        XCTAssertEqual(values.noLearningApps, ["com.apple.Terminal"])
        XCTAssertEqual(TypingSettings(engine: ["no_learning_apps": "x"]).noLearningApps, defaults.noLearningApps)
        let engine = MemoryEngineSettings()
        let model = TypingSettingsModel { engine }
        XCTAssertTrue(model.set("no_learning_apps", ["a.b"]))
        XCTAssertEqual(model.values.noLearningApps, ["a.b"])
        XCTAssertTrue(model.set("learning", false))
        XCTAssertFalse(model.values.learning)
        // Export, merge and clear go to the engine.
        let files = try! XCTUnwrap(model.learningFiles)
        XCTAssertTrue(files.exportLearning(to: URL(fileURLWithPath: "/tmp/x.tsv")))
        engine.learningSucceeds = false
        XCTAssertFalse(files.importLearning(from: URL(fileURLWithPath: "/tmp/x.tsv")))
        let word = LearnedEntry(text: "我", count: 1, streak: 1, day: "2026-12-15", reason: "learned", score: 1)
        engine.learned["hi"] = [word]
        XCTAssertFalse(files.tryClearLearning())
        XCTAssertEqual(engine.learned["hi"], [word])
        engine.learningSucceeds = true
        XCTAssertTrue(files.tryClearLearning())
        XCTAssertNil(engine.learned["hi"])
        XCTAssertEqual(engine.learningCalls, ["export", "import", "clear", "clear"])
    }

    func testBothShiftKeysCanDoubleTapWithoutReplacingTheSavedCycle() {
        let cycle = ["mixed", "quick", "direct"]
        let engine = MemoryEngineSettings([
            "left_shift": "english", "right_shift": "next", "shift_cycle": cycle,
        ])
        let model = TypingSettingsModel { engine }
        XCTAssertTrue(model.set("left_shift", "double_english"))
        model.reload()
        XCTAssertEqual(model.values.leftShift, "double_english")
        XCTAssertEqual(model.values.rightShift, "next")
        XCTAssertTrue(model.values.usesShiftCycle)

        XCTAssertTrue(model.set("right_shift", "double_english"))
        model.reload()
        XCTAssertEqual(model.values.leftShift, "double_english")
        XCTAssertEqual(model.values.rightShift, "double_english")
        XCTAssertFalse(model.values.usesShiftCycle)
        XCTAssertEqual(model.values.shiftCycle, cycle)
        XCTAssertEqual(engine.writes.count, 2)
    }

    func testTheShiftKeysCanGoThroughAList() throws {
        let values = TypingSettings(engine: [
            "left_shift": "next", "right_shift": "next", "shift_cycle": ["quick", "direct", "cangjie"],
        ])
        XCTAssertEqual(values.leftShift, "next")
        XCTAssertEqual(values.rightShift, "next")
        XCTAssertTrue(values.usesShiftCycle)
        XCTAssertFalse(TypingSettings(engine: ["left_shift": "english"]).usesShiftCycle)
        XCTAssertEqual(values.shiftCycle, ["quick", "direct", "cangjie"])
        // A list the engine would refuse is not read.
        let refused: [Any] = [["mixed"], ["mixed", "mixed"], ["mixed", "korean"], [1, 2], "mixed"]
        for list in refused {
            XCTAssertEqual(
                TypingSettings(engine: ["shift_cycle": list]).shiftCycle, TypingSettings.defaultShiftCycle)
        }

        XCTAssertEqual(values.shiftCycle(moving: "direct", by: -1), ["direct", "quick", "cangjie"])
        XCTAssertEqual(values.shiftCycle(moving: "direct", by: 1), ["quick", "cangjie", "direct"])
        XCTAssertNil(values.shiftCycle(moving: "quick", by: -1), "the first cannot go up")
        XCTAssertNil(values.shiftCycle(moving: "cangjie", by: 1), "the last cannot go down")
        XCTAssertEqual(values.shiftCycle(removing: "direct"), ["quick", "cangjie"])
        XCTAssertNil(
            TypingSettings(engine: ["shift_cycle": ["quick", "direct"]]).shiftCycle(removing: "quick"),
            "two are the fewest")
        XCTAssertEqual(values.notInShiftCycle, ["mixed", "jyutping", "pinyin"])
        XCTAssertEqual(values.shiftCycle(adding: "pinyin"), ["quick", "direct", "cangjie", "pinyin"])
        XCTAssertNil(values.shiftCycle(adding: "quick"), "already there")
        XCTAssertNil(values.shiftCycle(adding: "korean"))

        // The whole list goes to the engine.
        let engine = MemoryEngineSettings()
        let model = TypingSettingsModel { engine }
        XCTAssertTrue(model.set("left_shift", "next"))
        XCTAssertEqual(model.values.leftShift, "next")
        XCTAssertTrue(model.set("shift_cycle", ["cangjie", "mixed"]))
        XCTAssertEqual(model.values.shiftCycle, ["cangjie", "mixed"])
        XCTAssertEqual(engine.writes.last?["shift_cycle"] as? [String], ["cangjie", "mixed"])
        engine.accepts = false
        XCTAssertFalse(model.set("shift_cycle", ["mixed", "direct"]))
        XCTAssertEqual(model.values.shiftCycle, ["cangjie", "mixed"], "refused: nothing changes")
    }

    func testNoticesAreReadAndAMissingFileGivesNone() throws {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("notices-\(UUID()).json")
        try Data(#"[{"kind":"data","name":"A","url":"https://a","version":"1","license":"MIT","attribution":"by A","text":"MIT text"}]"#.utf8)
            .write(to: file)
        defer { try? FileManager.default.removeItem(at: file) }
        let notices = AboutInfo.notices(at: file)
        XCTAssertEqual(notices.map(\.name), ["A"])
        XCTAssertEqual(notices.first?.text, "MIT text")
        XCTAssertTrue(AboutInfo.notices(at: file.appendingPathExtension("missing")).isEmpty)
        XCTAssertTrue(AboutInfo.notices(at: nil).isEmpty)
    }

    func testTheEnginesValuesAreRead() {
        let values = TypingSettings(engine: [
            "script": "simplified", "english_space": "delayed", "english_auto_capital": false,
            "capital_at_line_start": false, "translation": "japanese", "primary": "cangjie",
            "primary_detected": "quick", "readings": ["pinyin": false, "japanese": false],
            "page_keys": "minus_equal", "japanese_numbers": "digits", "translation_typo": "x",
            "backspace_takes_back": true, "left_shift": "english", "right_shift": "next",
        ])
        XCTAssertTrue(values.backspaceTakesBack)
        XCTAssertEqual(values.leftShift, "english")
        XCTAssertEqual(values.rightShift, "next")
        XCTAssertEqual(
            TypingSettings(engine: ["english_space": "shown", "left_shift": "japanese"]).englishSpace,
            "shown")
        XCTAssertEqual(TypingSettings(engine: ["left_shift": "japanese"]).leftShift, "none")
        XCTAssertEqual(TypingSettings(engine: ["right_shift": "japanese"]).rightShift, "none")
        XCTAssertEqual(TypingSettings(engine: ["right_shift": "english"]).rightShift, "english")
        XCTAssertEqual(values.script, "simplified")
        XCTAssertEqual(values.englishSpace, "delayed")
        XCTAssertFalse(values.englishAutoCapital)
        XCTAssertFalse(values.capitalAtLineStart)
        XCTAssertEqual(values.translation, "japanese")
        XCTAssertEqual(values.primary, "cangjie")
        XCTAssertEqual(values.primaryDetected, "quick")
        XCTAssertEqual(values.readings["pinyin"], false)
        XCTAssertEqual(values.readings["quick"], true)
        XCTAssertEqual(values.pageKeys, "minus_equal")
        XCTAssertEqual(values.japaneseNumbers, "digits")
    }

    func testValuesTheWindowDoesNotKnowAreLeftAtTheDefault() {
        let values = TypingSettings(engine: ["script": "klingon", "english_auto_capital": "yes"])
        XCTAssertEqual(values.script, "traditional")
        XCTAssertTrue(values.englishAutoCapital)
    }

    func testAChangeGoesToTheEngineAtOnce() {
        let engine = MemoryEngineSettings()
        let model = TypingSettingsModel { engine }
        XCTAssertTrue(model.available)
        XCTAssertTrue(model.set("script", "simplified"))
        XCTAssertEqual(model.values.script, "simplified")
        XCTAssertEqual(engine.values["script"] as? String, "simplified")
        model.set("readings", ["emoji": false])
        XCTAssertEqual(model.values.readings["emoji"], false)
        XCTAssertEqual(model.values.readings["quick"], true)
        XCTAssertEqual(engine.writes.count, 2, "one key per write")
        XCTAssertEqual((engine.values["readings"] as? [String: Bool])?["emoji"], false)
    }

    func testARefusedChangeChangesNothing() {
        let engine = MemoryEngineSettings()
        engine.accepts = false
        let model = TypingSettingsModel { engine }
        XCTAssertFalse(model.set("translation", "off"))
        XCTAssertEqual(model.values.translation, "follow")
    }

    func testWithoutTheEngineTheWindowSaysSo() {
        let model = TypingSettingsModel { nil }
        XCTAssertFalse(model.available)
        XCTAssertFalse(model.set("script", "simplified"))
    }

    func testTheRealEngineCallsAreUsed() throws {
        let engine = try makeStubEngine()
        let model = TypingSettingsModel { engine }
        XCTAssertEqual(model.values.punctuation, "half")
        model.set("punctuation", "full")
        XCTAssertEqual(engine.settings()["punctuation"] as? String, "full")
        model.reload()
        XCTAssertEqual(model.values.punctuation, "full")
    }
}

/// The settings window: its menu line, its words and its preview.
final class SettingsWindowTests: XCTestCase {
    private var controller: HohoInputController!
    private var opened = 0
    private var savedOpen: (() -> Void)!

    override func setUpWithError() throws {
        AppContext.shared.display = FakeDisplay()
        AppContext.shared.status = FakeStatus()
        AppContext.shared.readSystemMode = { InputModes.mixed }
        AppContext.shared.keyPoster = FakeKeyPoster()
        AppContext.shared.engine = try makeStubEngine()
        savedOpen = AppContext.shared.openSettings
        AppContext.shared.openSettings = { [unowned self] in self.opened += 1 }
        controller = try XCTUnwrap(HohoInputController(server: nil, delegate: nil, client: nil))
    }

    override func tearDown() {
        AppContext.shared.openSettings = savedOpen
        AppContext.shared.engine = nil
        AppContext.shared.engineError = nil
        controller = nil
    }

    func testTheInputMenuEndsWithSettings() throws {
        let items = try XCTUnwrap(controller.menu()).items
        let last = try XCTUnwrap(items.last)
        // Outside the bundle the words fall back to the Chinese ones.
        XCTAssertEqual(last.title, "設定…")
        XCTAssertTrue(last.isEnabled)
        XCTAssertTrue(items[items.count - 2].isSeparatorItem)
        controller.perform(last.action, with: ["IMKCommandClient": FakeIMKClient()] as NSDictionary)
        XCTAssertEqual(opened, 1)
    }

    func testSettingsAreThereEvenWithoutTheEngine() throws {
        AppContext.shared.engine = nil
        AppContext.shared.engineError = "dictionary folder not found"
        controller = try XCTUnwrap(HohoInputController(server: nil, delegate: nil, client: nil))
        let last = try XCTUnwrap(controller.menu().items.last)
        XCTAssertEqual(last.action, #selector(HohoInputController.openSettings(_:)))
    }

    func testTheMenuLineIsInEveryLanguage() throws {
        let resources = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Resources")
        let expected = ["zh-Hant": "設定…", "ja": "設定…", "en": "Settings…"]
        for (language, title) in expected {
            let table = try XCTUnwrap(Strings.load(resources: resources, language: language), language)
            XCTAssertEqual(table["menu.settings"], title)
            Strings.table = table
            XCTAssertEqual(try XCTUnwrap(controller.menu().items.last).title, title)
            Strings.table = nil
        }
        // The language chosen in the settings, whatever the system's is.
        let words = ["zh-Hant": "介面語言", "ja": "表示言語", "en": "Interface language"]
        for language in InterfaceLanguage.allCases where language != .system {
            Strings.use(language, resources: resources)
            XCTAssertEqual(Strings.text("settings.language", "?"), words[language.rawValue])
            XCTAssertEqual(try XCTUnwrap(controller.menu().items.last).title, expected[language.rawValue])
        }
        Strings.use(.system, resources: resources)
        XCTAssertEqual(
            Strings.text("settings.language", "?"),
            Bundle.main.localizedString(forKey: "settings.language", value: "?", table: nil))
        // Every language has every word the others have.
        let tables = try ["zh-Hant", "ja", "en"].map {
            try XCTUnwrap(Strings.load(resources: resources, language: $0))
        }
        for table in tables {
            XCTAssertEqual(Set(table.keys), Set(tables[0].keys))
        }
    }

    func testThePreviewUsesTheRealViewsAndPlacement() {
        let canvas = PreviewCanvas(frame: .zero)
        canvas.settings = AppearanceSettings(colorMode: .light)
        XCTAssertTrue(canvas.candidates.superview === canvas)
        XCTAssertEqual(canvas.candidates.list.items.count, 6)
        let badge = canvas.badge.frame
        let window = canvas.candidates.frame
        XCTAssertEqual(badge.minX, window.minX, "both start where the typing starts")
        XCTAssertLessThan(badge.maxY, window.minY - PreviewCanvas.lineHeight)

        let tall = canvas.contentSize.height
        canvas.settings = AppearanceSettings(colorMode: .light, arrangement: .horizontal, badge: .hidden)
        XCTAssertTrue(canvas.badge.isHidden)
        XCTAssertLessThan(canvas.contentSize.height, tall)
    }

    /// Names of this test's own, so no installed input method hears them.
    private func uniqueNames() -> (Notification.Name, Notification.Name) {
        let id = UUID().uuidString
        return (Notification.Name("hoho-tests.open.\(id)"), Notification.Name("hoho-tests.opened.\(id)"))
    }

    func testARunningInstanceOpensItsWindowWhenAsked() {
        let (request, reply) = uniqueNames()
        let listener = SettingsWindowController(requestName: request, replyName: reply)
        var opened = 0
        listener.onOpenRequest = { opened += 1 }
        listener.listenForOpenRequests()
        defer { listener.stopListening() }
        XCTAssertTrue(SettingsWindowController.askRunningInstance(request: request, reply: reply, timeout: 5))
        XCTAssertEqual(opened, 1)
        XCTAssertFalse(listener.isOpen)
    }

    func testNobodyAnsweringIsReported() {
        let (request, reply) = uniqueNames()
        XCTAssertFalse(SettingsWindowController.askRunningInstance(request: request, reply: reply, timeout: 0.2))
    }

    func testTheWindowIsMadeWithoutShowingIt() {
        let model = AppearanceModel(store: MemoryAppearanceStore())
        let typing = TypingSettingsModel { MemoryEngineSettings() }
        let content = SettingsWindowController.makeContentView(appearance: model, typing: typing)
        let window = SettingsWindowController.makeWindow(content: content)
        XCTAssertFalse(window.isVisible)
        XCTAssertFalse(window.isReleasedWhenClosed)
        XCTAssertTrue(window.styleMask.contains(.closable))
        XCTAssertTrue(window.contentView === content)
        XCTAssertFalse(SettingsWindowController.shared.isOpen)
    }

    func testTheWindowIsDrawnAgainInTheChosenLanguage() {
        let resources = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Resources")
        let model = AppearanceModel(store: MemoryAppearanceStore())
        model.observe { Strings.use($0.language, resources: resources) }
        defer { Strings.use(.system, resources: resources) }
        let typing = TypingSettingsModel { MemoryEngineSettings() }
        let content = SettingsWindowController.makeContentView(appearance: model, typing: typing)
        let window = SettingsWindowController.makeWindow(content: content)
        // What the window draws (the SwiftUI views give no accessibility
        // tree to read here without a screen).
        func drawn(_ name: String) -> Data {
            RunLoop.main.run(until: Date().addingTimeInterval(0.1))
            window.layoutIfNeeded()
            let rep = content.bitmapImageRepForCachingDisplay(in: content.bounds)!
            content.cacheDisplay(in: content.bounds, to: rep)
            let png = rep.representation(using: .png, properties: [:])!
            if let folder = ProcessInfo.processInfo.environment["HOHO_TEST_DRAWINGS"] {
                try? png.write(to: URL(fileURLWithPath: folder).appendingPathComponent(name + ".png"))
            }
            return png
        }
        model.settings.language = .traditionalChinese
        let chinese = drawn("zh-Hant")
        model.settings.language = .english
        let english = drawn("en")
        model.settings.language = .japanese
        let japanese = drawn("ja")
        model.settings.language = .traditionalChinese
        XCTAssertNotEqual(chinese, english)
        XCTAssertNotEqual(english, japanese)
        XCTAssertEqual(drawn("zh-Hant-again"), chinese)
    }
}
