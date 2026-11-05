import XCTest
@testable import Oxkey

final class SSHConfigTests: XCTestCase {
    private func tempDir() throws -> URL {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
        return dir
    }

    func testCreatesMissingConfigWithoutBackup() throws {
        let url = try tempDir().appendingPathComponent(".ssh/config")
        let outcome = try SSHConfig.install(at: url)
        XCTAssertEqual(outcome, .init(backup: nil, changed: true))
        XCTAssertEqual(try String(contentsOf: url, encoding: .utf8), SSHConfig.block)
    }

    func testBacksUpAndPutsTheBlockAtTheTop() throws {
        let url = try tempDir().appendingPathComponent("config")
        try "Host work\n  User me\n".write(to: url, atomically: true, encoding: .utf8)
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
        let outcome = try SSHConfig.install(at: url)
        let backup = try XCTUnwrap(outcome.backup)
        XCTAssertEqual(try String(contentsOf: backup, encoding: .utf8), "Host work\n  User me\n")
        XCTAssertEqual(try String(contentsOf: url, encoding: .utf8), SSHConfig.block + "\nHost work\n  User me\n")
        XCTAssertEqual(try FileManager.default.attributesOfItem(atPath: url.path)[.posixPermissions] as? Int, 0o600)
    }

    func testSecondRunChangesNothing() throws {
        let url = try tempDir().appendingPathComponent("config")
        try "Host a\n".write(to: url, atomically: true, encoding: .utf8)
        try SSHConfig.install(at: url)
        let again = try SSHConfig.install(at: url)
        XCTAssertEqual(again, .init(backup: nil, changed: false))
        XCTAssertEqual(try String(contentsOf: url, encoding: .utf8).components(separatedBy: SSHConfig.begin).count, 2)
    }

    func testReplacesAnOutdatedBlockInPlace() throws {
        let url = try tempDir().appendingPathComponent("config")
        let old = "Host a\n\(SSHConfig.begin)\nHost *\n  IdentityAgent /old.sock\n\(SSHConfig.end)\nHost b\n"
        try old.write(to: url, atomically: true, encoding: .utf8)
        XCTAssertTrue(try SSHConfig.install(at: url).changed)
        XCTAssertEqual(try String(contentsOf: url, encoding: .utf8), "Host a\n\(SSHConfig.block)Host b\n")
    }

    func testWritesThroughASymlink() throws {
        let dir = try tempDir()
        let real = dir.appendingPathComponent("dotfiles-config")
        let link = dir.appendingPathComponent("config")
        try "Host a\n".write(to: real, atomically: true, encoding: .utf8)
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: real)
        try SSHConfig.install(at: link)
        XCTAssertNotNil(try? FileManager.default.destinationOfSymbolicLink(atPath: link.path))
        XCTAssertTrue(try String(contentsOf: real, encoding: .utf8).hasPrefix(SSHConfig.begin))
    }

    func testBinaryConfigIsLeftAlone() throws {
        let url = try tempDir().appendingPathComponent("config")
        let junk = Data([0xFF, 0xFE, 0x00, 0x80])
        try junk.write(to: url)
        XCTAssertThrowsError(try SSHConfig.install(at: url))
        XCTAssertEqual(try Data(contentsOf: url), junk)
    }
}
