import AppKit
import XCTest
@testable import Oxkey

@MainActor
extension XCTestCase {
    // apps/macos/OxkeyTests/TestSupport.swift -> repo root
    var fixture: URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<4 { url.deleteLastPathComponent() }
        return url.appendingPathComponent("core/tests/fixtures/kdbx4-password.kdbx")
    }

    /// A copy of a fixture in its own temp folder, removed after the test.
    func tempCopy(of name: String = "kdbx4-password.kdbx") throws -> URL {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
        let url = dir.appendingPathComponent(name)
        try FileManager.default.copyItem(at: fixture.deletingLastPathComponent().appendingPathComponent(name), to: url)
        return url
    }

    /// Own defaults domain per test, so the user's settings never leak in. Auto-save is off unless asked.
    func testDefaults(autoSave: Bool = false) -> UserDefaults {
        let name = "oxkey.tests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: name)!
        addTeardownBlock { UserDefaults().removePersistentDomain(forName: name) }
        defaults.set(autoSave, forKey: Preferences.autoSave)
        defaults.set(true, forKey: Preferences.browserPasskeys)
        return defaults
    }

    func unlocked(_ url: URL, autoSave: Bool = false) async -> VaultSession {
        let session = VaultSession(
            clipboard: Clipboard(pasteboard: NSPasteboard(name: .init(UUID().uuidString))),
            defaults: testDefaults(autoSave: autoSave)
        )
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.state, .unlocked)
        return session
    }
}
