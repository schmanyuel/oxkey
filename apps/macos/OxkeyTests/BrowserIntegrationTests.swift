import XCTest
@testable import Oxkey

final class BrowserIntegrationTests: XCTestCase {
    private var home: URL!

    override func setUpWithError() throws {
        home = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: home, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: home)
    }

    private func support(_ folder: String) -> URL {
        home.appendingPathComponent("Library/Application Support").appendingPathComponent(folder)
    }

    private func manifest(_ url: URL) throws -> NSDictionary {
        try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? NSDictionary)
    }

    func testExtraExtensionIDsAreAllowedInChromiumManifests() throws {
        let extra = "pooiohnlfgpkdioidkcaoaoclddfcafd"
        XCTAssertEqual(BrowserIntegration.extensionIDs(from: "\(extra), nonsense \(extra.uppercased()) \(BrowserIntegration.chromiumExtensionID)"), [extra, extra])
        for folder in ["Google/Chrome", "Mozilla"] {
            try FileManager.default.createDirectory(at: support(folder), withIntermediateDirectories: true)
        }
        let host = URL(fileURLWithPath: "/Applications/Oxkey.app/Contents/MacOS/oxkey-native-host")
        try BrowserIntegration.install(hostPath: host, extraIDs: [extra], home: home)
        XCTAssertEqual(try manifest(support("Google/Chrome/NativeMessagingHosts/dev.oxkey.browser.json"))["allowed_origins"] as? [String],
                       ["chrome-extension://\(BrowserIntegration.chromiumExtensionID)/", "chrome-extension://\(extra)/"])
        XCTAssertEqual(try manifest(support("Mozilla/NativeMessagingHosts/dev.oxkey.browser.json"))["allowed_extensions"] as? [String],
                       ["browser@oxkey.dev"])
    }

    func testInstallWritesOnlyInstalledBrowsers() throws {
        for folder in ["BraveSoftware/Brave-Browser", "Mozilla"] {
            try FileManager.default.createDirectory(at: support(folder), withIntermediateDirectories: true)
        }
        let host = URL(fileURLWithPath: "/Applications/Oxkey.app/Contents/MacOS/oxkey-native-host")
        let written = try BrowserIntegration.install(hostPath: host, home: home)

        let brave = support("BraveSoftware/Brave-Browser/NativeMessagingHosts/dev.oxkey.browser.json")
        let mozilla = support("Mozilla/NativeMessagingHosts/dev.oxkey.browser.json")
        XCTAssertEqual(Set(written.map(\.standardizedFileURL)), [brave.standardizedFileURL, mozilla.standardizedFileURL])
        XCTAssertEqual(try manifest(brave), [
            "name": "dev.oxkey.browser", "description": "Oxkey", "path": host.path, "type": "stdio",
            "allowed_origins": ["chrome-extension://\(BrowserIntegration.chromiumExtensionID)/"],
        ])
        XCTAssertEqual(try manifest(mozilla), [
            "name": "dev.oxkey.browser", "description": "Oxkey", "path": host.path, "type": "stdio",
            "allowed_extensions": ["browser@oxkey.dev"],
        ])
        // browsers that are not installed get no folder
        XCTAssertFalse(FileManager.default.fileExists(atPath: support("Google").path))
        XCTAssertFalse(FileManager.default.fileExists(atPath: support("Chromium").path))

        // another host's manifest stays
        let other = brave.deletingLastPathComponent().appendingPathComponent("other.host.json")
        try Data("{}".utf8).write(to: other)
        BrowserIntegration.uninstall(home: home)
        XCTAssertFalse(FileManager.default.fileExists(atPath: brave.path))
        XCTAssertFalse(FileManager.default.fileExists(atPath: mozilla.path))
        XCTAssertTrue(FileManager.default.fileExists(atPath: other.path))
    }
}
