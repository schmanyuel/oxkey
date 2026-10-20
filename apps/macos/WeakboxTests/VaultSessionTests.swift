import XCTest
import WeakboxKit
@testable import Weakbox

@MainActor
final class VaultSessionTests: XCTestCase {
    // apps/macos/WeakboxTests/VaultSessionTests.swift -> repo root
    private var fixture: URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<4 { url.deleteLastPathComponent() }
        return url.appendingPathComponent("core/tests/fixtures/kdbx4-password.kdbx")
    }

    func testUnlockWithFixtureLoadsTree() async {
        let session = VaultSession()
        await session.unlock(fileURL: fixture, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.state, .unlocked)
        XCTAssertNil(session.errorMessage)
        XCTAssertNotNil(session.root)
        let id = session.root?.children.first?.entries.first(where: { $0.title == "Ünïcødé 🔑" })?.id
        XCTAssertNotNil(id)
        XCTAssertEqual(session.entry(id: id!)?.title, "Ünïcødé 🔑")
        XCTAssertNil(session.entry(id: "nope"))
    }

    func testWrongPasswordSetsMessage() async {
        let session = VaultSession()
        await session.unlock(fileURL: fixture, password: "wrong", keyfileURL: nil)
        XCTAssertEqual(session.state, .locked)
        XCTAssertEqual(session.errorMessage, "Wrong password or key file")
        XCTAssertNil(session.root)
    }

    func testInvalidFileSetsMessage() async {
        let garbage = fixture.deletingLastPathComponent().appendingPathComponent("garbage.kdbx")
        let session = VaultSession()
        await session.unlock(fileURL: garbage, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.errorMessage, "Not a valid KeePass database")
    }

    func testLockDropsVault() async {
        let session = VaultSession()
        await session.unlock(fileURL: fixture, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.state, .unlocked)
        let id = session.root?.children.first?.entries.first?.id
        XCTAssertNotNil(id)
        XCTAssertNotNil(session.entry(id: id!))
        session.selectedEntryId = id
        session.lock()
        XCTAssertNil(session.root)
        XCTAssertEqual(session.state, .locked)
        XCTAssertNil(session.selectedEntryId)
        XCTAssertNil(session.entry(id: id!))
    }

    func testLockDuringUnlockDiscardsResult() async {
        let session = VaultSession()
        let unlocking = Task { await session.unlock(fileURL: fixture, password: "weakbox-test", keyfileURL: nil) }
        while session.state != .unlocking { await Task.yield() }
        session.lock()
        await unlocking.value
        XCTAssertEqual(session.state, .locked)
        XCTAssertNil(session.root)
        XCTAssertNil(session.errorMessage)
    }
}
