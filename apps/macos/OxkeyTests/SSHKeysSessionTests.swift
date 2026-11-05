import XCTest
import OxkeyKit
@testable import Oxkey

@MainActor
final class SSHKeysSessionTests: XCTestCase {
    private func keyFile(_ name: String) -> URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<4 { url.deleteLastPathComponent() }
        return url.appendingPathComponent("core/tests/fixtures/ssh/\(name)")
    }

    func testAddChangeAndRemoveAKey() async throws {
        let session = await unlocked(try tempCopy())
        let id = try XCTUnwrap(session.allEntries.first).id
        XCTAssertTrue(session.sshKeys.isEmpty)

        try session.addSSHKey(entryId: id, file: keyFile("ed25519"), confirm: false)
        let key = try XCTUnwrap(session.sshKeys.first)
        XCTAssertEqual(key.entryId, id)
        XCTAssertEqual(key.algorithm, "ssh-ed25519")
        XCTAssertTrue(key.allowUse)
        XCTAssertFalse(key.confirm)
        XCTAssertTrue(session.isDirty)

        try session.setSSHKeyOptions(entryId: id, allowUse: true, confirm: true)
        XCTAssertEqual(session.sshKeys.first?.confirm, true)

        try session.removeSSHKey(entryId: id)
        XCTAssertTrue(session.sshKeys.isEmpty)
    }

    func testAPublicKeyIsRefusedWithAReason() async throws {
        let session = await unlocked(try tempCopy())
        let id = try XCTUnwrap(session.allEntries.first).id
        XCTAssertThrowsError(try session.addSSHKey(entryId: id, file: keyFile("ed25519.pub"), confirm: false)) {
            XCTAssertTrue(VaultSession.message(for: $0).contains("not an OpenSSH private key"))
        }
        XCTAssertTrue(session.sshKeys.isEmpty)
    }

    func testLockingForgetsTheKeys() async throws {
        let session = await unlocked(try tempCopy())
        try session.addSSHKey(entryId: try XCTUnwrap(session.allEntries.first).id, file: keyFile("ecdsa"), confirm: false)
        XCTAssertEqual(session.sshKeys.count, 1)
        session.lock()
        XCTAssertTrue(session.sshKeys.isEmpty)
        XCTAssertNil(session.agentVault)
    }
}
