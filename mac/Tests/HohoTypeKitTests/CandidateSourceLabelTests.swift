import AppKit
import XCTest

@testable import HohoTypeKit

final class CandidateSourceLabelTests: XCTestCase {
    private let items: [EngineReply.Candidate] = [
        .init(label: "1", text: "我", note: "速成"),
        .init(label: "2", text: "的", note: "速成"),
        .init(label: "3", text: "得", note: "速成", pinned: true),
        .init(label: "4", text: "日", note: "日文"),
        .init(label: "5", text: "Hi", note: "英文"),
        .init(label: "6", text: "hi", note: "英文"),
        .init(label: "7", text: "等", note: "速成"),
    ]

    func testFullIsTheDefaultAndTheSettingSurvivesRelaunch() throws {
        let name = "hoho-source-label-test-\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }
        let store = DefaultsAppearanceStore(defaults: defaults)
        XCTAssertEqual(store.load().sourceLabels, .full)
        defaults.set("unknown", forKey: AppearanceSettings.Key.sourceLabels)
        XCTAssertEqual(store.load().sourceLabels, .full)
        for style in CandidateSourceLabels.allCases {
            store.save(AppearanceSettings(sourceLabels: style))
            XCTAssertEqual(DefaultsAppearanceStore(defaults: defaults).load().sourceLabels, style)
        }
    }

    func testCompactKeepsTheStartOfEachRunAndTheHighlightedOrPinnedSource() throws {
        for arrangement in CandidateArrangement.allCases {
            let view = CandidateView()
            view.settings.arrangement = arrangement
            var page = CandidateList(items: items, highlighted: 5, page: 1, pageCount: 3)
            view.update(page)
            XCTAssertTrue(view.layout.rows.allSatisfy { $0.note != nil })
            let before = view.layout.rows.map(\.frame)
            view.settings.sourceLabels = .compact
            XCTAssertEqual(view.layout.rows.map { $0.note != nil }, [true, false, true, true, true, true, true])
            XCTAssertEqual(view.layout.rows.map(\.frame), before)
            let pinned = view.layout.rows[2]
            let pin = try XCTUnwrap(pinned.pin)
            XCTAssertGreaterThan(pin.minX, pinned.text.maxX)
            XCTAssertLessThan(pin.maxX, try XCTUnwrap(pinned.note).minX)
            XCTAssertEqual(view.layout.rowIndex(at: CGPoint(x: pin.midX, y: pin.midY)), 2)
            page.highlighted = 1
            view.update(page)
            XCTAssertEqual(view.layout.rows.map { $0.note != nil }, [true, true, true, true, true, false, true])
            XCTAssertEqual(view.layout.rows.map(\.frame), before)
            if arrangement == .vertical {
                XCTAssertEqual(Set(view.layout.rows.compactMap { $0.note?.maxX }).count, 1)
            }
        }
    }

    func testOffRemovesTheSpaceAndPinWithoutChangingTheCandidates() {
        let page = CandidateList(items: items, highlighted: 2)
        for arrangement in CandidateArrangement.allCases {
            let view = CandidateView()
            view.settings.arrangement = arrangement
            let size = view.update(page)
            view.settings.sourceLabels = .off
            XCTAssertTrue(view.layout.rows.allSatisfy { $0.note == nil && $0.pin == nil })
            XCTAssertLessThan(view.layout.size.width, size.width)
            XCTAssertEqual(view.list, page)
            view.settings.sourceLabels = .full
            XCTAssertEqual(view.layout.size, size)
            XCTAssertNotNil(view.layout.rows[2].pin)
        }
    }

    func testHorizontalPreviewFitsTheSmallSettingsWindowAndExpandsAgain() {
        let canvas = PreviewCanvas(frame: .zero)
        canvas.settings.arrangement = .horizontal
        canvas.minimumWidth = 640 - 2 * 12
        XCTAssertEqual(canvas.contentSize.width, canvas.minimumWidth)
        XCTAssertGreaterThanOrEqual(canvas.candidates.list.items.count, 4)
        canvas.minimumWidth = 720 - 2 * 12
        XCTAssertEqual(canvas.candidates.list.items.count, canvas.mixedCount)
    }

    func testSettingsPreviewUsesAllThreeModes() {
        let canvas = PreviewCanvas(frame: .zero)
        let count = canvas.candidates.list.items.count
        XCTAssertTrue(canvas.candidates.layout.rows.allSatisfy { $0.note != nil })
        canvas.settings.sourceLabels = .compact
        let labels = canvas.candidates.layout.rows.compactMap(\.note)
        XCTAssertGreaterThan(labels.count, 0)
        XCTAssertLessThan(labels.count, count)
        canvas.settings.sourceLabels = .off
        XCTAssertTrue(canvas.candidates.layout.rows.allSatisfy { $0.note == nil && $0.pin == nil })
    }
}
