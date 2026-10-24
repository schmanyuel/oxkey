import CryptoKit
import Foundation
import Security

struct PairedBrowser: Identifiable, Equatable {
    let id: String
    let browser: String
    let paired: Date
}

/// Shared secrets of paired browser extensions, in the data protection keychain (one item per
/// pairing, account = pairing id). Every connection proves the secret with HMAC-SHA256 over a nonce.
@MainActor
final class BrowserPairing {
    enum Failure: Error { case keychain(OSStatus) }

    private let service: String

    /// Tests pass a unique service so they never touch real pairings.
    init(service: String = "dev.oxkey.browser-pairing") {
        self.service = service
    }

    func pair(browser: String) throws -> (id: String, secret: Data) {
        let secret = Data(SymmetricKey(size: .bits256).withUnsafeBytes { Array($0) })
        let id = UUID().uuidString
        var query = baseQuery(id)
        query[kSecValueData as String] = secret
        query[kSecAttrLabel as String] = browser
        query[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let status = SecItemAdd(query as CFDictionary, nil)
        guard status == errSecSuccess else { throw Failure.keychain(status) }
        return (id, secret)
    }

    func verify(id: String, nonce: Data, mac: Data) -> Bool {
        var query = baseQuery(id)
        query[kSecReturnData as String] = true
        var result: AnyObject?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess,
              let secret = result as? Data else { return false }
        return HMAC<SHA256>.isValidAuthenticationCode(mac, authenticating: nonce, using: SymmetricKey(data: secret))
    }

    func list() -> [PairedBrowser] {
        var query = baseQuery(nil)
        query[kSecReturnAttributes as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitAll
        var result: AnyObject?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess,
              let items = result as? [[String: Any]] else { return [] }
        return items.compactMap { item in
            guard let id = item[kSecAttrAccount as String] as? String else { return nil }
            return PairedBrowser(
                id: id,
                browser: item[kSecAttrLabel as String] as? String ?? "Browser",
                paired: item[kSecAttrCreationDate as String] as? Date ?? .distantPast)
        }
        .sorted { $0.paired > $1.paired }
    }

    func remove(id: String) {
        SecItemDelete(baseQuery(id) as CFDictionary)
    }

    private func baseQuery(_ id: String?) -> [String: Any] {
        var query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecUseDataProtectionKeychain as String: true,
            kSecAttrService as String: service,
        ]
        if let id { query[kSecAttrAccount as String] = id }
        return query
    }
}
