import AppKit
import XCTest

@testable import HohoTypeKit

final class InputAssistTests: XCTestCase {
    func testDefaultsAndStubSettingsRoundTrip() throws {
        let engine = try makeStubEngine()
        let model = TypingSettingsModel { engine }
        let initial = model.values
        XCTAssertEqual(model.values.homophones, "jyutping")
        XCTAssertEqual(model.values.codeHint, "quick")
        for reading in ["off", "pinyin", "jyutping"] {
            XCTAssertTrue(model.set(TypingSettings.Key.homophones, reading))
            for hint in ["off", "cangjie", "both", "quick"] {
                XCTAssertTrue(model.set(TypingSettings.Key.codeHint, hint))
                XCTAssertEqual(model.values.codeHint, hint)
                model.reload()
                XCTAssertEqual(model.values.homophones, reading)
                XCTAssertEqual(model.values.codeHint, hint)
            }
        }
        XCTAssertFalse(engine.setSettings(["homophones": "quick", "code_hint": "off"]))
        XCTAssertFalse(engine.setSettings(["code_hint": "pinyin"]))
        model.reload()
        XCTAssertEqual(model.values, initial)
    }

    func testUnknownValuesUseDefaultsAndARejectedEditPreservesPreviousSettings() {
        let invalid = TypingSettings(engine: ["homophones": false, "code_hint": "unknown"])
        XCTAssertEqual(invalid, TypingSettings())
        let engine = MemoryEngineSettings(["homophones": "pinyin", "code_hint": "both"])
        let model = TypingSettingsModel { engine }
        engine.accepts = false
        XCTAssertFalse(model.set(TypingSettings.Key.codeHint, "off"))
        XCTAssertFalse(model.set(TypingSettings.Key.homophones, "off"))
        XCTAssertEqual(model.values.codeHint, "both")
        XCTAssertEqual(model.values.homophones, "pinyin")
    }

    func testHorizontalHintsWrapOnlyWhenNecessaryAndKeepTheFooterVisible() throws {
        let items = (1...9).map {
            EngineReply.Candidate(label: String($0), text: "塵", note: "粵同音", codeHint: "速 ig · 倉 ipg")
        }
        var list = CandidateList(items: items, highlighted: 0, page: 1, pageCount: 3, input: "nw")
        let view = CandidateView()
        view.settings.arrangement = .horizontal
        view.settings.sourceLabels = .compact
        view.update(list)
        let singleLine = view.layout
        view.metrics.lineMaximumWidth = singleLine.size.width
        view.update(list)
        XCTAssertEqual(view.layout, singleLine)

        // Even if only the page counter overflows, keep it with the last candidate.
        for width in [singleLine.size.width - 1, 540] {
            view.metrics.lineMaximumWidth = width
            let size = view.update(list)
            let rows = view.layout.rows
            XCTAssertGreaterThan(size.height, singleLine.size.height)
            XCTAssertLessThanOrEqual(size.width, width)
            XCTAssertEqual(rows.count, items.count)
            let rule = try XCTUnwrap(view.layout.rule)
            let input = try XCTUnwrap(view.layout.input)
            let footer = try XCTUnwrap(view.layout.footer)
            let last = try XCTUnwrap(rows.last)
            XCTAssertEqual(last.frame.midY, rule.midY)
            XCTAssertLessThan(last.frame.maxX, rule.minX)
            XCTAssertLessThan(rule.maxX, input.minX)
            XCTAssertLessThan(input.maxX, footer.minX)
            XCTAssertLessThan(footer.maxX, size.width)
            for (index, row) in rows.enumerated() {
                let hint = try XCTUnwrap(row.codeHint)
                XCTAssertTrue(row.frame.contains(hint))
                XCTAssertTrue(CGRect(origin: .zero, size: size).contains(row.frame))
                XCTAssertEqual(view.layout.rowIndex(at: CGPoint(x: hint.midX, y: hint.midY)), index)
                XCTAssertFalse(rows.prefix(index).contains { $0.frame.intersects(row.frame) })
            }
            list.highlighted = list.highlighted == 0 ? 8 : 0
            XCTAssertEqual(view.update(list), size)
            XCTAssertEqual(view.layout.rows.map(\.frame), rows.map(\.frame))
        }
    }

    func testHintAndSourceAreIndependentFromEachOtherAndFromHitTesting() throws {
        let json = """
        {"candidates":[
          {"text":"陳","label":"1","note":"速成"},
          {"text":"塵","label":"2","note":"粵同音","code_hint":"速 ig · 倉 ipg"},
          {"text":"樄","label":"3","note":"粵同音","code_hint":"速 dw"},
          {"text":"塵","label":"4","note":"拼音","code_hint":"倉 ipg","pinned":true},
          {"text":"Hi","label":"5","note":"英文","code_hint":false}
        ]}
        """
        let reply = try XCTUnwrap(EngineReply.parse(Data(json.utf8)))
        XCTAssertEqual(reply.candidates.map(\.codeHint), [nil, "速 ig · 倉 ipg", "速 dw", "倉 ipg", nil])
        let list = CandidateList(items: reply.candidates, highlighted: 1, page: 1, pageCount: 3, input: "nw")
        for arrangement in CandidateArrangement.allCases {
            let view = CandidateView()
            view.settings.arrangement = arrangement
            let full = view.update(list)
            for style in CandidateSourceLabels.allCases {
                view.settings.sourceLabels = style
                let rows = view.layout.rows
                XCTAssertNil(rows[0].codeHint)
                XCTAssertNil(rows[4].codeHint)
                for i in 1...3 {
                    let row = rows[i]
                    let hint = try XCTUnwrap(row.codeHint)
                    XCTAssertGreaterThan(hint.minX, row.text.maxX)
                    XCTAssertLessThan(hint.maxX, row.pin?.minX ?? row.note?.minX ?? row.frame.maxX)
                    XCTAssertTrue(row.frame.contains(hint))
                    XCTAssertEqual(view.layout.rowIndex(at: CGPoint(x: hint.midX, y: hint.midY)), i)
                }
                if arrangement == .vertical {
                    XCTAssertEqual(Set(rows.compactMap { $0.codeHint?.minX }).count, 1)
                } else {
                    XCTAssertLessThan(try XCTUnwrap(rows.last).frame.maxX, try XCTUnwrap(view.layout.rule).minX)
                }
                if style == .compact {
                    XCTAssertNil(rows[2].note)
                    XCTAssertEqual(view.layout.size, full)
                }
                if style == .off {
                    XCTAssertTrue(rows.allSatisfy { $0.note == nil && $0.pin == nil })
                }
                XCTAssertEqual(view.list, list)
            }
        }
    }
}
