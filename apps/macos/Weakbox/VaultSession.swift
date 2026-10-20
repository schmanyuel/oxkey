import Foundation
import Observation
import WeakboxKit

@MainActor
@Observable
final class VaultSession {
    enum State { case locked, unlocking, unlocked }

    var state: State = .locked
    var root: GroupNode?
    var selectedGroupId: String?
    var selectedEntryId: String?
    var errorMessage: String?
    var fileURL: URL?
    /// Set by the Open menu command; the unlock screen shows the file chooser.
    var openRequested = false

    private var vault: Vault?
    /// Bumped by every unlock and lock; a finished open whose token is stale is discarded.
    private var attempt = 0

    func unlock(fileURL: URL, password: String, keyfileURL: URL?) async {
        guard state != .unlocking else { return }
        self.fileURL = fileURL
        errorMessage = nil
        state = .unlocking
        attempt += 1
        let token = attempt
        let path = fileURL.path
        let keyPath = keyfileURL?.path
        // The KDF is slow: keep it off the main actor.
        let result = await Task.detached {
            Result { try Vault.open(path: path, password: password.isEmpty ? nil : password, keyfilePath: keyPath) }
        }.value
        guard token == attempt else { return }
        switch result {
        case .success(let vault):
            self.vault = vault
            reloadTree()
            selectedGroupId = root?.id
            selectedEntryId = nil
            state = .unlocked
        case .failure(let error):
            errorMessage = Self.message(for: error)
            state = .locked
        }
    }

    func lock() {
        attempt += 1
        vault = nil
        root = nil
        selectedGroupId = nil
        selectedEntryId = nil
        state = .locked
    }

    func reloadTree() {
        root = vault?.root()
    }

    func entry(id: String) -> EntryDetail? {
        try? vault?.entry(id: id)
    }

    /// Cmd+O: back to the unlock screen with the file chooser open.
    func requestOpen() {
        lock()
        openRequested = true
    }

    private static func message(for error: Error) -> String {
        switch error as? VaultError {
        case .WrongCredentials: "Wrong password or key file"
        case .InvalidFile: "Not a valid KeePass database"
        default: error.localizedDescription
        }
    }
}
