import XCTest
@testable import HohoTypeKit

final class WelcomeTests: XCTestCase {
    func testOnlyFreshProfilesAreOfferedSetupEvenAcrossEngineRelaunch() throws {
        let id = "hoho.welcome.tests." + UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: id))
        defer { defaults.removePersistentDomain(forName: id) }
        let gate = WelcomeGate(defaults: defaults)
        gate.prepare(existing: false)
        XCTAssertTrue(gate.pending)
        // Engine startup may write the local time zone before the first real field.
        let next = WelcomeGate(defaults: defaults)
        next.prepare(existing: true)
        XCTAssertTrue(next.pending)
        next.finish()
        gate.prepare(existing: false)
        XCTAssertFalse(gate.pending)
        XCTAssertFalse(next.pending)
    }

    func testUpgradesKeepTheirProfileWithoutOpeningSetup() throws {
        let id = "hoho.welcome.tests." + UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: id))
        defer { defaults.removePersistentDomain(forName: id) }
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(id)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let gate = WelcomeGate(defaults: defaults)
        XCTAssertFalse(gate.hasProfile(at: root))
        for name in ["settings.json", "learning.tsv", "learning.log", "preferences.json", "snippets.json"] {
            let file = root.appendingPathComponent(name)
            try Data().write(to: file)
            XCTAssertTrue(gate.hasProfile(at: root))
            try FileManager.default.removeItem(at: file)
        }
        defaults.set("ja", forKey: AppearanceSettings.Key.language)
        gate.prepare(existing: gate.hasProfile(at: root))
        XCTAssertFalse(gate.pending)
    }

    func testWelcomeOnlyChangesOptionsOnFinishAndCanRetry() throws {
        let id = "hoho.welcome.tests." + UUID().uuidString
        let defaults = try XCTUnwrap(UserDefaults(suiteName: id))
        defer { defaults.removePersistentDomain(forName: id) }
        let gate = WelcomeGate(defaults: defaults)
        gate.prepare(existing: false)
        let engine = MemoryEngineSettings(["learning": false, "left_shift": "none"])
        let model = TypingSettingsModel { engine }
        var draft = WelcomePreferences.suggested(model.values)
        XCTAssertTrue(engine.writes.isEmpty)
        XCTAssertEqual(draft.leftShift, "english")
        XCTAssertEqual(draft.rightShift, "english")
        XCTAssertEqual(draft.punctuation, "auto")
        draft.useChineseOnly()
        draft.primary = "jyutping"
        engine.accepts = false
        XCTAssertFalse(model.saveWelcome(draft, gate: gate))
        XCTAssertTrue(gate.pending)
        XCTAssertEqual(model.values.leftShift, "none")
        engine.accepts = true
        XCTAssertTrue(model.saveWelcome(draft, gate: gate))
        XCTAssertFalse(gate.pending)
        XCTAssertEqual(engine.writes.count, 1)
        XCTAssertFalse(model.values.learning)
        XCTAssertFalse(model.values.isEnabled("english"))
        XCTAssertEqual(model.values.primary, "jyutping")
        XCTAssertEqual(model.values.leftShift, "english")
        XCTAssertTrue(WelcomePreferences(model.values).changes.isEmpty)
    }

    func testTranslationsCoverBothPages() throws {
        let mac = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
        var reference: Set<String>?
        for language in ["zh-Hant", "en", "ja"] {
            let table = try XCTUnwrap(Strings.load(resources: mac.appendingPathComponent("Resources"), language: language))
            let keys = Set(table.keys.filter { $0.hasPrefix("welcome.") })
            XCTAssertGreaterThan(keys.count, 10)
            XCTAssertEqual(keys, reference ?? keys)
            reference = keys
        }
    }
}
