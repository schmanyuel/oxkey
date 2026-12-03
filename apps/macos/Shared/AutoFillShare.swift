import AuthenticationServices
import Foundation
import OxkeyKit
import Security

/// Hands the database to the AutoFill extension. The extension is sandboxed and cannot read the
/// database at its own path, so the app copies the encrypted file into the app group container
/// after every open and save, together with the original path (which names the Touch ID item).
/// No password or key goes there. While Oxkey is off in the AutoFill settings nothing is shared
/// and an earlier copy is deleted.
struct AutoFillShare: Sendable {
    /// The app group this process is signed with (`$(TeamIdentifierPrefix)dev.oxkey.Oxkey` in both
    /// entitlements files), read from its own entitlements so no team ID lives in the source.
    /// nil in a build signed without the entitlement.
    static var appGroup: String? {
        guard let task = SecTaskCreateFromSelf(nil),
              let groups = SecTaskCopyValueForEntitlement(
                  task, "com.apple.security.application-groups" as CFString, nil) as? [String]
        else { return nil }
        return groups.first
    }

    struct Source: Codable, Sendable {
        /// Path of the original database file.
        let path: String
    }

    /// nil when the app group container is unavailable (a build signed without the entitlement).
    let directory: URL?
    /// Off in tests: share regardless of the AutoFill setting and leave the system's suggestions
    /// alone.
    let usesSystemStore: Bool

    init() {
        directory = Self.appGroup
            .flatMap { FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: $0) }?
            .appendingPathComponent("AutoFill", isDirectory: true)
        usesSystemStore = true
    }

    init(directory: URL) {
        self.directory = directory
        usesSystemStore = false
    }

    private var databaseURL: URL? { directory?.appendingPathComponent("database.kdbx") }
    private var sourceURL: URL? { directory?.appendingPathComponent("source.json") }

    /// App: shares `database` (read from disk, so call it after a save) and replaces the system's
    /// AutoFill suggestions with `identities` that have a username.
    func publish(database: URL, identities: [CredentialIdentity]) async throws {
        guard let directory, let databaseURL, let sourceURL else { return }
        if usesSystemStore, await !ASCredentialIdentityStore.shared.state().isEnabled {
            for url in [databaseURL, sourceURL] { try? FileManager.default.removeItem(at: url) }
            return
        }
        let source = try JSONEncoder().encode(Source(path: database.path))
        try await Task.detached {
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            try Data(contentsOf: database).write(to: databaseURL, options: .atomic)
            try source.write(to: sourceURL, options: .atomic)
        }.value
        guard usesSystemStore else { return }
        let suggestions: [any ASCredentialIdentity] = identities.filter { !$0.username.isEmpty }.map {
            ASPasswordCredentialIdentity(
                serviceIdentifier: ASCredentialServiceIdentifier(identifier: $0.host, type: .domain),
                user: $0.username,
                recordIdentifier: $0.entryId
            )
        }
        try await ASCredentialIdentityStore.shared.replaceCredentialIdentities(suggestions)
    }

    /// Extension: the shared database and its original location, or nil if the app shared none.
    func load() -> (database: Data, source: URL)? {
        guard let databaseURL, let sourceURL,
              let json = try? Data(contentsOf: sourceURL),
              let source = try? JSONDecoder().decode(Source.self, from: json),
              let database = try? Data(contentsOf: databaseURL)
        else { return nil }
        return (database, URL(fileURLWithPath: source.path))
    }
}
