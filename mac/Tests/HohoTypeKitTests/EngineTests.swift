import CHoho
import XCTest

@testable import HohoTypeKit

final class EngineTests: XCTestCase {
    private func temporaryFolder() throws -> URL {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("hoho-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }

    func testMissingDictionariesGiveAMessageNotACrash() throws {
        let base = try temporaryFolder()
        XCTAssertThrowsError(
            try Engine(
                dictionaryFolder: base.appendingPathComponent("nowhere").path,
                userFolder: base.appendingPathComponent("user").path)
        ) { error in
            let message = (error as? EngineOpenError)?.message ?? ""
            XCTAssertFalse(message.isEmpty)
        }
    }

    func testOpeningCreatesTheUserFolderAndKeepsWhatIsInIt() throws {
        let base = try temporaryFolder()
        let dictionary = base.appendingPathComponent("dict")
        let user = base.appendingPathComponent("Application Support/hoho type")
        try FileManager.default.createDirectory(at: dictionary, withIntermediateDirectories: true)

        var engine: Engine? = try Engine(dictionaryFolder: dictionary.path, userFolder: user.path)
        XCTAssertTrue(FileManager.default.fileExists(atPath: user.path))
        engine = nil

        // What the user has there survives opening again (a restart after a crash).
        let learning = user.appendingPathComponent("learning.log")
        try Data("kept".utf8).write(to: learning)
        engine = try Engine(dictionaryFolder: dictionary.path, userFolder: user.path)
        engine?.flush()
        engine = nil
        XCTAssertEqual(try Data(contentsOf: learning), Data("kept".utf8))
    }

    func testTheStandInSaysWhatItIs() throws {
        XCTAssertTrue(try makeStubEngine().isStub)
    }

    func testTimeZoneIsToldOnlyWhenItDiffers() throws {
        let engine = try makeStubEngine()
        XCTAssertEqual((engine.settings()["utc_offset_minutes"] as? NSNumber)?.intValue, 480)
        engine.syncTimeZone(offsetMinutes: 540)
        XCTAssertEqual((engine.settings()["utc_offset_minutes"] as? NSNumber)?.intValue, 540)
        engine.syncTimeZone(offsetMinutes: -300)
        XCTAssertEqual((engine.settings()["utc_offset_minutes"] as? NSNumber)?.intValue, -300)
        XCTAssertTrue(engine.setSettings(["punctuation": "full"]))
    }

    func testTheArrowsAreToldHowTheMenuIsLaidOut() throws {
        let engine = try makeStubEngine()
        XCTAssertEqual(engine.settings()["menu_arrangement"] as? String, "vertical")
        engine.syncArrangement(.horizontal)
        XCTAssertEqual(engine.settings()["menu_arrangement"] as? String, "horizontal")
        engine.syncArrangement(.vertical)
        XCTAssertEqual(engine.settings()["menu_arrangement"] as? String, "vertical")
    }

    func testTheSelfTestPassesOnTheStandIn() throws {
        let dictionary = FileManager.default.temporaryDirectory
            .appendingPathComponent("hoho-tests-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dictionary, withIntermediateDirectories: true)
        XCTAssertTrue(SelfTest.run(dictionaryFolder: dictionary.path))
        XCTAssertTrue(SelfTest.benchmark(dictionaryFolder: dictionary.path, rounds: 1))
    }

    func testSessionOutlivesTheEngineReference() throws {
        var engine: Engine? = try makeStubEngine()
        let session = try XCTUnwrap(engine?.makeSession(mode: UInt32(HOHO_MODE_MIXED)))
        engine = nil
        let reply = session.key(
            KeyInput(key: UInt32(HOHO_KEY_CHARACTER), character: 97), timeMs: 1, beforeCaret: nil)
        XCTAssertTrue(reply.handled)
        XCTAssertEqual(reply.preedit?.text, "a")
        XCTAssertEqual(reply.mode, .mixed)
    }

    func testEveryCallAnswers() throws {
        let engine = try makeStubEngine()
        let session = try XCTUnwrap(engine.makeSession(mode: UInt32(HOHO_MODE_MIXED)))
        XCTAssertEqual(session.finish(timeMs: 1).mode, .mixed)
        _ = session.key(
            KeyInput(key: UInt32(HOHO_KEY_CHARACTER), character: 97), timeMs: 2, beforeCaret: "前文 ")
        XCTAssertEqual(session.choose(index: 1, timeMs: 3, beforeCaret: "").commit, "候選")
        XCTAssertEqual(session.setMode(UInt32(HOHO_MODE_ENGLISH), timeMs: 4).mode, .english)
        XCTAssertEqual(session.setMode(1, timeMs: 5).mode, .mixed, "a mode the engine has no name for is mixed")
        XCTAssertEqual(session.choose(index: -1, timeMs: 5, beforeCaret: nil), .passThrough)
    }

    func testRandomKeysNeverBreakTheShell() throws {
        let engine = try makeStubEngine()
        let client = FakeTextClient("開頭")
        let display = FakeDisplay()
        let poster = FakeKeyPoster()
        let scheduler = ManualScheduler()
        var now: UInt64 = 1000
        let session = ClientSession(
            engine: engine, systemModeIdentifier: InputModes.mixed, display: display,
            keyPoster: poster, clock: { now }, schedule: { scheduler.schedule($0, $1) })

        var generator = SystemRandomNumberGenerator()
        let keyCodes: [UInt16] = [49, 36, 51, 53, 48, 126, 125, 123, 124, 116, 121, 117, 115, 119]
        let characters = Array("abcxyzABC123456789-=,.!? ")
        for step in 0..<5000 {
            now += UInt64.random(in: 1...400, using: &generator)
            switch Int.random(in: 0..<10, using: &generator) {
            case 0...4:
                let character = characters.randomElement(using: &generator) ?? "a"
                _ = session.handle(Keys.character(String(character)), client: client)
            case 5, 6:
                _ = session.handle(
                    Keys.special(keyCodes.randomElement(using: &generator) ?? 49), client: client)
            case 7:
                let key: UInt16 = Bool.random(using: &generator) ? Keys.leftShift : Keys.rightShift
                let down = Bool.random(using: &generator)
                _ = session.handle(
                    Keys.flagsChanged(key, flags: down ? Keys.shiftFlag : 0), client: client)
            case 8:
                if let count = display.list?.items.count, count > 0 {
                    session.choose(index: Int.random(in: 0..<count + 1, using: &generator), client: client)
                }
            default:
                if step % 3 == 0 { session.finish(client: client) }
                scheduler.runAll()
            }
            if let marked = client.marked {
                XCTAssertLessThanOrEqual(NSMaxRange(marked), client.text.length)
            }
        }
        scheduler.runAll()
        session.finish(client: client)
        XCTAssertNil(client.marked)
        XCTAssertNil(display.list)
    }
}
