import XCTest
@testable import HohoTypeKit

final class AboutTests: XCTestCase {
    func testCompactSourceRetainsAttributionWithOrWithoutASeparateLicenceFile() throws {
        let source = try JSONDecoder().decode(Notice.self, from: Data(#"""
        {"kind":"data","sourceID":"wikidata","name":"Wikidata labels and aliases",
         "url":"https://www.wikidata.org/","version":"2026","license":"CC0-1.0",
         "attribution":"Wikidata contributors","text":""}
        """#.utf8))
        XCTAssertEqual(source.title, "Wikidata")
        XCTAssertEqual(source.sourceURL?.host, "www.wikidata.org")
        XCTAssertEqual(source.credits, "CC0-1.0\nWikidata contributors")
        let resources = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Resources")
        let previous = Strings.table
        defer { Strings.table = previous }
        for language in ["zh-Hant", "en", "ja"] {
            Strings.table = try XCTUnwrap(Strings.load(resources: resources, language: language))
            XCTAssertFalse(source.detail.isEmpty)
            XCTAssertNotEqual(source.detail, source.license)
            XCTAssertNotEqual(source.detail, source.attribution)
        }
    }

    func testUnlabelledLibraryKeepsItsFullLicenceAndDoesNotOfferALocalLink() throws {
        let library = try JSONDecoder().decode(Notice.self, from: Data(#"""
        {"kind":"code","name":"Library","url":"file:///example","version":"1",
         "license":"MIT","attribution":"","text":"Full MIT text"}
        """#.utf8))
        XCTAssertEqual(library.title, library.name)
        XCTAssertEqual(library.detail, "MIT")
        XCTAssertEqual(library.text, "Full MIT text")
        XCTAssertNil(library.sourceURL)
    }
}
