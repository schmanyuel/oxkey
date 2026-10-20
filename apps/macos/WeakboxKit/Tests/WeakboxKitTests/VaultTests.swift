import XCTest
import WeakboxKit

final class VaultTests: XCTestCase {
    // .../apps/macos/WeakboxKit/Tests/WeakboxKitTests/VaultTests.swift -> repo root
    private let fixture: String = {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<6 { url.deleteLastPathComponent() }
        return url.appendingPathComponent("core/tests/fixtures/kdbx4-password.kdbx").path
    }()

    func testOpensFixture() throws {
        let vault = try Vault.open(path: fixture, password: "weakbox-test", keyfilePath: nil)
        let names = vault.root().children.map(\.name)
        XCTAssertTrue(names.contains("Email"))
        XCTAssertTrue(names.contains("Banking"))
    }

    func testWrongPasswordThrows() {
        XCTAssertThrowsError(try Vault.open(path: fixture, password: "nope", keyfilePath: nil)) { error in
            guard case VaultError.WrongCredentials = error else {
                return XCTFail("expected WrongCredentials, got \(error)")
            }
        }
    }
}
