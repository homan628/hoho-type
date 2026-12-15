import AppKit
import XCTest

@testable import HohoTypeKit

final class CandidatePreferenceTests: XCTestCase {
    private func menuEvent(_ view: CandidateView, at index: Int) throws -> NSEvent {
        let rect = view.layout.rows[index].frame
        let point = view.convert(NSPoint(x: rect.midX, y: rect.midY), to: nil)
        return try XCTUnwrap(NSEvent.mouseEvent(
            with: .rightMouseDown, location: point, modifierFlags: [], timestamp: 0,
            windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
    }

    func testCandidateDetailsDoNotChangeTheAvailableActions() throws {
        let json = #"""
        {"candidates":[
            {"text":"我","note":"速成","sources":["速成","倉頡"],"can_customize":true,
             "pinned":true,"preference":"always","pick_count":12},
            {"text":"他","note":"速成","can_customize":true,"preference":"boost"},
            {"text":"的","note":"速成","can_customize":true,"pick_count":-1}
        ]}
        """#
        let reply = try XCTUnwrap(EngineReply.parse(Data(json.utf8)))
        let candidate = try XCTUnwrap(reply.candidates.first)
        XCTAssertTrue(candidate.pinned)
        XCTAssertEqual(candidate.sources, ["速成", "倉頡"])
        XCTAssertEqual(candidate.preference, "always")
        XCTAssertEqual(candidate.pickCount, 12)
        XCTAssertFalse(reply.candidates[1].pinned)
        XCTAssertNil(reply.candidates[2].pickCount)
        let view = CandidateView()
        view.update(CandidateList(items: reply.candidates))
        view.onPreference = { _, _ in XCTFail("Opening the menu must not change preferences") }
        let pinned = try XCTUnwrap(view.menu(for: menuEvent(view, at: 0)))
        let details = try XCTUnwrap(pinned.items.first)
        XCTAssertEqual(details.title, "速成、倉頡 · 選用 12 次")
        XCTAssertNil(details.action)
        XCTAssertFalse(details.isEnabled)
        let pin = try XCTUnwrap(pinned.items.compactMap(\.submenu).first)
        XCTAssertEqual(pin.items.filter { $0.state == .on }.map(\.title), [PreferenceAction.always.title])
        XCTAssertEqual(pin.items.map(\.title), [PreferenceAction.always.title, PreferenceAction.chinese.title])
        XCTAssertEqual(pinned.items.filter { $0.action != nil && $0.submenu == nil }.map(\.title),
                       [PreferenceAction.boost, .lower, .reset, .forget].map(\.title))
        let boosted = try XCTUnwrap(view.menu(for: menuEvent(view, at: 1)))
        XCTAssertEqual(boosted.items.first?.title, "速成")
        XCTAssertEqual(boosted.items.filter { $0.state == .on }.map(\.title), [PreferenceAction.boost.title])
        let plain = try XCTUnwrap(view.menu(for: menuEvent(view, at: 2)))
        XCTAssertEqual(plain.items.first?.title, "速成")
        XCTAssertFalse(plain.items.contains { $0.state == .on })
        XCTAssertFalse(plain.items.contains { $0.title == PreferenceAction.reset.title })
    }

    func testPreferencesNeverChooseAndStaleMenusAreIgnored() throws {
        _ = NSApplication.shared // Dispatch NSMenu actions through NSApp.
        let view = CandidateView()
        let list = CandidateList(items: [
            .init(label: "1", text: "的"), .init(label: "2", text: "我", canCustomize: true, preference: "lower"),
        ])
        view.update(list)
        view.onChoose = { _ in XCTFail("A context action should not commit") }
        let click = try menuEvent(view, at: 1)
        XCTAssertNil(view.menu(for: click), "Preview panels have no actions")
        var changes: [PreferenceAction] = []
        view.onPreference = { index, action in
            XCTAssertEqual(index, 1)
            changes.append(action)
        }
        XCTAssertNil(view.menu(for: try menuEvent(view, at: 0)), "A partial candidate cannot be customized")
        let menu = try XCTUnwrap(view.menu(for: click))
        let pin = try XCTUnwrap(menu.items.compactMap(\.submenu).first)
        for index in pin.items.indices { pin.performActionForItem(at: index) }
        let actions = menu.items.enumerated().filter { $0.element.action != nil && $0.element.submenu == nil }
        for (index, _) in actions { menu.performActionForItem(at: index) }
        XCTAssertEqual(changes, PreferenceAction.allCases)
        changes.removeAll()
        view.update(list)
        menu.performActionForItem(at: try XCTUnwrap(actions.first?.offset))
        pin.performActionForItem(at: 0)
        XCTAssertTrue(changes.isEmpty, "Even identical rows may belong to another field")
    }

    func testCandidatePanelYieldsToItsOwnMenuOnlyWhileOpen() throws {
        let panel = CandidatePanel()
        let window = panel.makePanel() // Remains off screen.
        let normalLevel = window.level
        let view = panel.view
        view.update(CandidateList(items: [.init(label: "1", text: "我", canCustomize: true)]))
        let menu = try XCTUnwrap(view.menu(for: menuEvent(view, at: 0)))
        menu.delegate?.menuWillOpen?(menu)
        XCTAssertLessThan(window.level.rawValue, NSWindow.Level.popUpMenu.rawValue)
        menu.delegate?.menuDidClose?(menu)
        XCTAssertEqual(window.level, normalLevel)
        XCTAssertFalse(window.isVisible)
    }

    func testCodesAreLookedUpOnlyWhenOpeningTheSubmenu() throws {
        let engine = try makeStubEngine()
        let view = CandidateView()
        let list = CandidateList(items: [
            .init(label: "1", text: "hi", canCustomize: true),
            .init(label: "2", text: "我", canCustomize: true),
            .init(label: "3", text: "詞"),
        ])
        view.onChoose = { _ in XCTFail("Read-only menu") }
        view.onPreference = { _, _ in XCTFail("Read-only menu") }
        var lookups: [String] = []
        view.codesForText = { text in
            lookups.append(text)
            return engine.codes(for: text)
        }
        view.update(list)
        let english = try XCTUnwrap(view.menu(for: menuEvent(view, at: 0)))
        XCTAssertNil(english.items.last?.submenu)
        let menu = try XCTUnwrap(view.menu(for: menuEvent(view, at: 1)))
        let codes = try XCTUnwrap(menu.items.last?.submenu)
        XCTAssertTrue(lookups.isEmpty)
        codes.delegate?.menuNeedsUpdate?(codes)
        codes.delegate?.menuNeedsUpdate?(codes)
        XCTAssertEqual(lookups, ["我"])
        XCTAssertEqual(codes.items.map { $0.title }, ["速成  hi", "拼音  wo"])
        XCTAssertTrue(codes.items.allSatisfy { !$0.isEnabled && $0.action == nil })
        let partial = try XCTUnwrap(view.menu(for: menuEvent(view, at: 2)))
        XCTAssertEqual(partial.items.count, 1, "Partial matches allow lookup only")
        let missing = try XCTUnwrap(partial.items.first?.submenu)
        missing.delegate?.menuNeedsUpdate?(missing)
        XCTAssertEqual(missing.items.map { $0.title }, ["沒有其他輸入碼"])
        XCTAssertEqual(lookups, ["我", "詞"])
        XCTAssertNil(engine.codes(for: "我\0hidden"))
    }

    func testLookupUsesOriginalSpellingForSimplifiedCandidates() throws {
        let json = #"{"handled":true,"candidates":[{"label":"1","text":"输","base":"輸"}]}"#
        let reply = try XCTUnwrap(EngineReply.parse(Data(json.utf8)))
        XCTAssertEqual(reply.candidates.first?.text, "输")
        let view = CandidateView()
        view.update(CandidateList(items: reply.candidates))
        var lookup: String?
        view.codesForText = { text in lookup = text; return [] }
        let menu = try XCTUnwrap(view.menu(for: menuEvent(view, at: 0)))
        let codes = try XCTUnwrap(menu.items.first?.submenu)
        codes.delegate?.menuNeedsUpdate?(codes)
        XCTAssertEqual(lookup, "輸")
    }

    func testChangingAPreferenceRefreshesThePageWithoutCommitting() throws {
        let engine = try makeStubEngine()
        let client = FakeTextClient()
        let display = FakeDisplay()
        let session = ClientSession(
            engine: engine, systemModeIdentifier: InputModes.mixed, display: display,
            keyPoster: FakeKeyPoster())
        for key in ["h", "i", "="] {
            XCTAssertTrue(session.handle(Keys.character(key), client: client))
        }
        let before = try XCTUnwrap(display.list)
        XCTAssertEqual(before.page, 1)
        let expected = before.items[1].text
        XCTAssertFalse(session.setPreference(index: 9, action: .always, client: client))
        XCTAssertEqual(display.list, before)
        XCTAssertTrue(session.setPreference(index: 1, action: .always, client: client))
        XCTAssertEqual(client.markedString, "hi")
        XCTAssertEqual(display.list?.page, 0)
        XCTAssertEqual(display.list?.items.first?.text, expected)
        XCTAssertEqual(engine.preferences(), [CandidatePreference(key: "hi", text: expected, action: .always)])
        session.choose(index: 0, client: client)
        XCTAssertEqual(client.string, expected)
        XCTAssertNil(client.markedString)
        XCTAssertFalse(session.setPreference(index: 0, action: .forget, client: client))
        XCTAssertTrue(engine.setPreference(key: "hi", text: expected, action: .reset))
        XCTAssertEqual(engine.preferences(), [])
        XCTAssertFalse(engine.setPreference(key: "hi\0unseen", text: expected, action: .always))
        XCTAssertFalse(engine.setPreference(key: "hi", text: expected + "\0unseen", action: .always))
    }
}
