import Foundation
import LocalAuthentication
import Security

/// Master password (and key file path) of a database in the data protection keychain, readable only
/// after Touch ID. `.biometryCurrentSet` invalidates the item when fingerprints are added or removed,
/// and `ThisDeviceOnly` keeps it out of backups and iCloud Keychain.
struct TouchIDStore: Sendable {
    struct Credential: Codable, Sendable {
        let password: String
        let keyfilePath: String?
    }

    enum Failure: Error {
        case cancelled
        case keychain(OSStatus)
    }

    /// Separate services keep test items away from the real ones.
    var service = "dev.oxkey.Oxkey.touch-id"

    static var isAvailable: Bool {
        LAContext().canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil)
    }

    /// Asks for Touch ID (or the Mac's login password) before a secret is shown, e.g. a passkey's
    /// private key. False if the user cancels.
    static func confirmOwner(reason: String) async -> Bool {
        (try? await LAContext().evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)) ?? false
    }

    /// Checks for an item without showing Touch ID.
    func hasCredential(for database: URL) -> Bool {
        let context = LAContext()
        context.interactionNotAllowed = true
        var query = baseQuery(database)
        query[kSecUseAuthenticationContext as String] = context
        let status = SecItemCopyMatching(query as CFDictionary, nil)
        // the item exists but needs authentication to be read
        return status == errSecSuccess || status == errSecInteractionNotAllowed
    }

    func store(_ credential: Credential, for database: URL) throws {
        remove(for: database)
        var error: Unmanaged<CFError>?
        guard let access = SecAccessControlCreateWithFlags(
            nil, kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly, .biometryCurrentSet, &error
        ) else {
            throw error!.takeRetainedValue() as Error
        }
        var query = baseQuery(database)
        query[kSecValueData as String] = try JSONEncoder().encode(credential)
        query[kSecAttrAccessControl as String] = access
        query[kSecAttrLabel as String] = "Oxkey Touch ID: \(database.lastPathComponent)"
        let status = SecItemAdd(query as CFDictionary, nil)
        guard status == errSecSuccess else { throw Failure.keychain(status) }
    }

    /// Shows Touch ID and returns the stored credential. Blocks until the user answers, so call it
    /// off the main actor.
    func load(for database: URL, reason: String) throws -> Credential {
        let context = LAContext()
        context.localizedReason = reason
        var query = baseQuery(database)
        query[kSecReturnData as String] = true
        query[kSecUseAuthenticationContext as String] = context
        var result: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        switch status {
        case errSecSuccess:
            guard let data = result as? Data else { throw Failure.keychain(errSecDecode) }
            return try JSONDecoder().decode(Credential.self, from: data)
        case errSecUserCanceled, errSecAuthFailed:
            throw Failure.cancelled
        default:
            throw Failure.keychain(status)
        }
    }

    func remove(for database: URL) {
        SecItemDelete(baseQuery(database) as CFDictionary)
    }

    private func baseQuery(_ database: URL) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecUseDataProtectionKeychain as String: true,
            kSecAttrService as String: service,
            // one item per database file; symlinks resolved so both paths share it
            kSecAttrAccount as String: database.resolvingSymlinksInPath().path,
        ]
    }
}
