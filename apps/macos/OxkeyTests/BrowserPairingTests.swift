import CryptoKit
import Security
import XCTest
@testable import Oxkey

@MainActor
final class BrowserPairingTests: XCTestCase {
    private let service = "dev.oxkey.browser-pairing.tests.\(UUID())"
    private var pairing: BrowserPairing!

    override func setUp() {
        // XCTest calls setUp on the main thread; the pre-Xcode 26 SDK does not annotate it
        MainActor.assumeIsolated { pairing = BrowserPairing(service: service) }
    }

    override func tearDown() {
        SecItemDelete([
            kSecClass as String: kSecClassGenericPassword,
            kSecUseDataProtectionKeychain as String: true,
            kSecAttrService as String: service,
        ] as CFDictionary)
    }

    private func mac(_ secret: Data, _ nonce: Data) -> Data {
        Data(HMAC<SHA256>.authenticationCode(for: nonce, using: SymmetricKey(data: secret)))
    }

    func testPairThenVerify() throws {
        let (id, secret) = try pairing.pair(browser: "Chrome")
        XCTAssertEqual(secret.count, 32)
        let nonce = Data((0..<16).map { _ in UInt8.random(in: 0...255) })
        let good = mac(secret, nonce)
        XCTAssertTrue(pairing.verify(id: id, nonce: nonce, mac: good))
        XCTAssertFalse(pairing.verify(id: id, nonce: Data(nonce.reversed()) + [1], mac: good))
        var bad = good
        bad[0] ^= 1
        XCTAssertFalse(pairing.verify(id: id, nonce: nonce, mac: bad))
        XCTAssertFalse(pairing.verify(id: id, nonce: nonce, mac: good.dropLast()))
    }

    func testUnknownIdFails() {
        let nonce = Data([1, 2, 3])
        XCTAssertFalse(pairing.verify(id: UUID().uuidString, nonce: nonce, mac: mac(Data(count: 32), nonce)))
    }

    func testListAndRemove() throws {
        let first = try pairing.pair(browser: "Chrome")
        Thread.sleep(forTimeInterval: 1.1)
        let second = try pairing.pair(browser: "Firefox")
        let list = pairing.list()
        XCTAssertEqual(list.map(\.browser), ["Firefox", "Chrome"])
        XCTAssertEqual(list.map(\.id), [second.id, first.id])
        pairing.remove(id: first.id)
        XCTAssertEqual(pairing.list().map(\.id), [second.id])
        let nonce = Data([9])
        XCTAssertFalse(pairing.verify(id: first.id, nonce: nonce, mac: mac(first.secret, nonce)))
        XCTAssertTrue(pairing.verify(id: second.id, nonce: nonce, mac: mac(second.secret, nonce)))
    }
}
