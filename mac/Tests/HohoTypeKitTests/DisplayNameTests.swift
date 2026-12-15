import Foundation
import XCTest
@testable import HohoTypeKit

final class DisplayNameTests: XCTestCase {
    func testInputMenuNameMatchesProductInEveryLocalization() throws {
        let resources = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Resources")
        let plist = try PropertyListSerialization.propertyList(
            from: Data(contentsOf: resources.appendingPathComponent("Info.plist")), format: nil)
        let info = try XCTUnwrap(plist as? [String: Any])
        XCTAssertEqual(info["CFBundleIdentifier"] as? String, InputModes.bundleIdentifier)
        let modes = try XCTUnwrap(info["ComponentInputModeDict"] as? [String: Any])
        XCTAssertEqual(modes["tsVisibleInputModeOrderedArrayKey"] as? [String], [InputModes.mixed])
        for key in ["CFBundleDisplayName", "CFBundleName"] {
            XCTAssertEqual(info[key] as? String, "HoHo Type")
        }
        for language in ["en", "zh-Hant", "ja"] {
            let file = resources.appendingPathComponent("\(language).lproj/InfoPlist.strings")
            let table = try PropertyListSerialization.propertyList(from: Data(contentsOf: file), format: nil)
            let names = try XCTUnwrap(table as? [String: String])
            for key in ["CFBundleName", "CFBundleDisplayName", InputModes.bundleIdentifier, InputModes.mixed] {
                XCTAssertEqual(names[key], "HoHo Type", "\(language) – \(key)")
            }
            XCTAssertTrue(names[InputModes.english]?.hasPrefix("HoHo Type") == true)
            XCTAssertNotEqual(names[InputModes.english], names[InputModes.mixed])
        }
    }
}
