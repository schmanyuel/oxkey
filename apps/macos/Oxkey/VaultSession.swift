import AppKit
import Foundation
import Observation
import OxkeyKit

extension GroupNode {
    func find(_ groupId: String) -> GroupNode? {
        if id == groupId { return self }
        for child in children {
            if let hit = child.find(groupId) { return hit }
        }
        return nil
    }

    /// Entries in this group and all subgroups.
    var totalEntryCount: Int {
        entries.count + children.reduce(0) { $0 + $1.totalEntryCount }
    }

    /// Ids of the groups from this one down to `groupId`, both included; nil if it is not inside.
    func path(to groupId: String) -> [String]? {
        if id == groupId { return [id] }
        for child in children {
            if let rest = child.path(to: groupId) { return [id] + rest }
        }
        return nil
    }
}

/// Request to show the entry editor sheet: a new entry in `groupId`, or `entry` being edited.
struct EditorRequest: Identifiable {
    let id = UUID()
    let groupId: String
    let entry: EntryDetail?
}

/// What a bulk icon download covers: the whole database or one group with its subgroups.
enum IconScope: Equatable { case database, group(String) }

/// A running bulk icon download, counted in hosts.
struct IconProgress: Equatable {
    var done: Int
    var total: Int
}

@MainActor
@Observable
final class VaultSession {
    enum State { case locked, unlocking, unlocked }
    /// What to do once unsaved edits are saved or discarded.
    enum PendingAction { case lock, open, create, quit, closeWindow }

    static let changedOnDiskMessage = "The database was changed by another app, and the changes could not be merged automatically. Your changes were not saved."
    static let reopenWarning = "Reopening discards your unsaved changes."

    var state: State = .locked
    var root: GroupNode?
    /// Group id of the KeePass recycle bin, if the database has one.
    private(set) var recycleBinId: String?
    /// Selection tag of the sidebar's "All Entries" row; no group has this id.
    static let allEntriesId = "oxkey.all-entries"
    /// Automatic sidebar sections next to "All Entries"; their tags are not group ids either.
    enum Section: String, CaseIterable {
        case passkeys = "oxkey.passkeys", sshKeys = "oxkey.ssh-keys"
        var title: String { self == .passkeys ? "Passkeys" : "SSH Keys" }
        var symbol: String { self == .passkeys ? "person.badge.key" : "terminal" }
        func contains(_ e: EntrySummary) -> Bool { self == .passkeys ? e.hasPasskey : e.hasSshKey }
    }
    static func isSection(_ id: String?) -> Bool { id.flatMap(Section.init(rawValue:)) != nil }
    var selectedGroupId: String? {
        didSet {
            guard selectedGroupId != oldValue else { return }
            selectedEntryId = nil
            // picking a group leaves the search results
            searchText = ""
        }
    }
    var selectedEntryId: String?
    /// Toolbar search field. Non-empty: the entry list shows `searchResults` instead of the group.
    var searchText = "" {
        didSet { if searchText != oldValue { updateSearch() } }
    }
    private(set) var searchResults: [EntrySummary] = []
    var errorMessage: String?
    var fileURL: URL?
    /// Set by the Open menu command; the unlock screen shows the file chooser.
    var openRequested = false
    /// Set by the New Database menu command; the unlock screen shows the save panel.
    var createRequested = false

    /// Unsaved edits exist (updated after every edit and save).
    private(set) var isDirty = false
    private(set) var isSaving = false
    /// Time of the last successful save of this session, for the "Saved" confirmation.
    private(set) var lastSaved: Date?
    /// Lock/open/quit/close was requested with unsaved edits: ask Save / Discard / Cancel.
    var pendingUnsavedPrompt = false
    private(set) var pendingAction: PendingAction = .lock
    /// A KDBX 3.1 database is about to be saved: ask before upgrading it to KDBX 4.
    var pendingUpgradePrompt = false
    /// Message of the last failed edit/save, shown as an alert.
    var actionError: String?
    /// The failed save was a `ChangedOnDisk`: offer to reopen the database.
    var changedOnDisk = false
    /// The last save failed, so the edits exist only in memory: offer "Save a Copy…".
    var saveFailed = false
    var editor: EditorRequest?

    @ObservationIgnored private var upgradeThen: PendingAction?
    @ObservationIgnored let clipboard: Clipboard
    @ObservationIgnored let touchID: TouchIDStore
    /// nil: the database is not shared with the AutoFill extension (tests).
    @ObservationIgnored private let autoFill: AutoFillShare?
    /// The last hand-over to the AutoFill extension; tests await it.
    @ObservationIgnored private(set) var autoFillSharing: Task<Void, Never>?
    @ObservationIgnored let defaults: UserDefaults
    @ObservationIgnored private let fetchFavicon: @Sendable (URL) async throws -> Data
    /// The last automatic favicon download; tests await it.
    @ObservationIgnored private(set) var iconDownload: Task<Void, Never>?
    /// Lock/open/quit/close requested while a save was running: done once it finished.
    @ObservationIgnored private var afterSave: PendingAction?
    @ObservationIgnored private var vault: Vault?
    /// The open vault for the SSH agent; nil while locked.
    var agentVault: Vault? { vault }
    /// Decoded custom icons by id; read on every row draw, so not observed. Dropped on lock.
    @ObservationIgnored private(set) var iconCache: [String: NSImage] = [:]
    /// Bumped by every unlock and lock; a finished open or save whose token is stale is discarded.
    /// The browser bridge forgets its per-unlock state when it changes.
    private(set) var attempt = 0
    @ObservationIgnored private var offeredLaunchTouchID = false

    init(
        clipboard: Clipboard = Clipboard(),
        touchID: TouchIDStore = TouchIDStore(),
        autoFill: AutoFillShare? = nil,
        defaults: UserDefaults = .standard,
        fetchFavicon: @escaping @Sendable (URL) async throws -> Data = { try await Favicon.fetch(for: $0) }
    ) {
        self.clipboard = clipboard
        self.touchID = touchID
        self.autoFill = autoFill
        self.defaults = defaults
        self.fetchFavicon = fetchFavicon
        Preferences.register(in: defaults)
        // previews left behind by a crash
        Self.removePreviews()
        // a database that was moved, deleted or sits on an unmounted volume is not chosen
        if let path = defaults.string(forKey: Preferences.lastDatabase), FileManager.default.fileExists(atPath: path) {
            fileURL = URL(fileURLWithPath: path)
        }
    }

    // MARK: Unlock / lock

    /// `rememberTouchID`: after a successful unlock, store (true) or forget (false) the credentials
    /// for Touch ID; nil leaves Touch ID as it is.
    func unlock(fileURL: URL, password: String, keyfileURL: URL?, rememberTouchID: Bool? = nil) async {
        await unlock(fileURL: fileURL, password: password, keyfilePath: keyfileURL?.path, rememberTouchID: rememberTouchID)
        if state == .unlocked { stampPasswordUnlock(fileURL) }
    }

    /// Touch ID is paused for this database: the master password was last typed more than
    /// `Preferences.passwordPromptDays` ago. The stored credentials stay; typing the password
    /// restarts the interval. A database seen for the first time starts its interval now.
    func passwordPromptDue(for fileURL: URL, now: Date = .now) -> Bool {
        guard let last = passwordStamps()[fileURL.path] else {
            stampPasswordUnlock(fileURL, at: now)
            return false
        }
        let days = defaults.integer(forKey: Preferences.passwordPromptDays)
        return days > 0 && now.timeIntervalSince(last) > Double(days) * 86_400
    }

    private func passwordStamps() -> [String: Date] {
        defaults.dictionary(forKey: Preferences.passwordUnlocks) as? [String: Date] ?? [:]
    }

    private func stampPasswordUnlock(_ fileURL: URL, at date: Date = .now) {
        var stamps = passwordStamps()
        stamps[fileURL.path] = date
        defaults.set(stamps, forKey: Preferences.passwordUnlocks)
    }

    @discardableResult
    private func unlock(fileURL: URL, password: String, keyfilePath: String?, rememberTouchID: Bool?) async -> Error? {
        let path = fileURL.path
        let credential = TouchIDStore.Credential(password: password, keyfilePath: keyfilePath)
        return await load(fileURL, remember: rememberTouchID.map { $0 ? credential : nil }) {
            try Vault.open(path: path, password: password.isEmpty ? nil : password, keyfilePath: keyfilePath)
        }
    }

    /// Writes a new, empty database to `fileURL` (replacing a file the save panel confirmed) and opens it.
    func create(fileURL: URL, password: String, keyfileURL: URL?, rememberTouchID: Bool = false) async {
        let path = fileURL.path
        let keyPath = keyfileURL?.path
        let credential = TouchIDStore.Credential(password: password, keyfilePath: keyPath)
        await load(fileURL, remember: rememberTouchID ? credential : nil) {
            try Vault.create(path: path, password: password, keyfilePath: keyPath)
        }
        if state == .unlocked { stampPasswordUnlock(fileURL) }
    }

    // MARK: Touch ID

    static let touchIDOutdatedMessage = "The password changed since Touch ID was set up. Unlock with the password to set it up again."

    /// Touch ID is set up for this database (checked without showing Touch ID).
    func hasTouchID(for fileURL: URL) -> Bool {
        TouchIDStore.isAvailable && touchID.hasCredential(for: fileURL)
    }

    /// Deletes the stored Touch ID credentials for this database; the next unlock needs the password.
    func forgetTouchID(for fileURL: URL) {
        touchID.remove(for: fileURL)
    }

    /// Once per app run, when the unlock screen first shows: asks for Touch ID right away if it is
    /// set up for the last database. Later unlock screens (after locking) wait for the button.
    func offerTouchIDAtLaunch() async {
        guard !offeredLaunchTouchID else { return }
        offeredLaunchTouchID = true
        guard state == .locked, let fileURL, hasTouchID(for: fileURL) else { return }
        await unlockWithTouchID(fileURL: fileURL)
    }

    /// Asks for Touch ID and unlocks with the stored credentials. Cancelling does nothing. Stored
    /// credentials that no longer open the database are deleted.
    func unlockWithTouchID(fileURL: URL) async {
        // paused: the unlock screen asks for the password (and says why)
        guard state != .unlocking, !passwordPromptDue(for: fileURL) else { return }
        self.fileURL = fileURL
        errorMessage = nil
        let store = touchID
        let reason = "unlock \u{201C}\(fileURL.deletingPathExtension().lastPathComponent)\u{201D}"
        // load() waits for the Touch ID prompt: keep it off the main actor.
        let result = await Task.detached { Result { try store.load(for: fileURL, reason: reason) } }.value
        switch result {
        case .success(let credential):
            let error = await unlock(fileURL: fileURL, password: credential.password,
                                     keyfilePath: credential.keyfilePath, rememberTouchID: nil)
            if (error as? VaultError) == .WrongCredentials {
                touchID.remove(for: fileURL)
                errorMessage = Self.touchIDOutdatedMessage
            }
        case .failure(TouchIDStore.Failure.cancelled):
            break
        case .failure:
            errorMessage = "Touch ID is not available for this database. Unlock with the password."
        }
    }

    /// `remember`: store (some) or forget (nil) the Touch ID credentials once the vault is open;
    /// the outer nil leaves Touch ID alone. Returns the open error, if any.
    @discardableResult
    private func load(
        _ fileURL: URL,
        remember: TouchIDStore.Credential?? = .none,
        _ makeVault: @escaping @Sendable () throws -> Vault
    ) async -> Error? {
        guard state != .unlocking else { return nil }
        self.fileURL = fileURL
        errorMessage = nil
        state = .unlocking
        attempt += 1
        let token = attempt
        // The KDF is slow: keep it off the main actor.
        let result = await Task.detached { Result { try makeVault() } }.value
        guard token == attempt else { return nil }
        switch result {
        case .success(let vault):
            self.vault = vault
            reloadTree()
            isDirty = false
            selectedGroupId = Self.allEntriesId
            // no entry preselected: the detail pane shows the idle screen
            selectedEntryId = nil
            state = .unlocked
            defaults.set(fileURL.path, forKey: Preferences.lastDatabase)
            shareWithAutoFill()
            switch remember {
            case .none: break
            case .some(.none): touchID.remove(for: fileURL)
            case .some(.some(let credential)):
                do {
                    try touchID.store(credential, for: fileURL)
                } catch {
                    actionError = "Touch ID could not be set up: \(error.localizedDescription)"
                }
            }
            return nil
        case .failure(let error):
            errorMessage = Self.message(for: error)
            state = .locked
            return error
        }
    }

    /// Drops the vault without asking. Use `requestLock` where unsaved edits may exist.
    func lock() {
        attempt += 1
        cancelIconDownload()
        iconOffer = nil
        iconSummary = nil
        showsAudit = false
        showsSSHKeys = false
        addingSSHKey = nil
        sshKeys = []
        showsCredentials = false
        showsEncryption = false
        auditReport = nil
        breachCounts = nil
        vault = nil
        iconCache = [:]
        upgradeThen = nil
        afterSave = nil
        lastSaved = nil
        root = nil
        recycleBinId = nil
        searchText = ""
        searchResults = []
        selectedGroupId = nil
        selectedEntryId = nil
        isDirty = false
        isSaving = false
        pendingUnsavedPrompt = false
        pendingUpgradePrompt = false
        changedOnDisk = false
        saveFailed = false
        actionError = nil
        editor = nil
        previewURL = nil
        state = .locked
        clipboard.clearLastCopy()
    }

    /// Locks and returns true. Otherwise returns false and does `action` later: after a running
    /// save, after an auto-save of unsaved edits, or after the Save / Discard / Cancel prompt
    /// (`pendingUnsavedPrompt`) when auto-save is off. An open entry editor refuses without a
    /// prompt (typed text would be lost): the user finishes or cancels it first.
    @discardableResult
    func requestLock(then action: PendingAction = .lock) -> Bool {
        if editor != nil { return false }
        if isSaving {
            afterSave = action
            return false
        }
        if isDirty {
            if canAutoSave {
                Task { await saveReporting(then: action) }
            } else {
                pendingAction = action
                pendingUnsavedPrompt = true
            }
            return false
        }
        lock()
        return true
    }

    /// Inactivity, sleep or screen lock. An open editor's draft is discarded (locking matters more),
    /// unsaved edits are saved first when auto-save is on; otherwise the unsaved prompt shows and the
    /// database stays open. Skipped while an error alert waits, so a failing save is not retried.
    func autoLock() {
        guard state == .unlocked, actionError == nil else { return }
        editor = nil
        requestLock()
    }

    /// Cmd+O: back to the unlock screen with the file chooser open.
    func requestOpen() {
        if requestLock(then: .open) { openRequested = true }
    }

    /// Cmd+Shift+N: back to the unlock screen with the save panel for a new database.
    func requestCreate() {
        if requestLock(then: .create) { createRequested = true }
    }

    /// Answer of the Save / Discard / Cancel prompt.
    func resolveUnsavedPrompt(save: Bool?) async {
        pendingUnsavedPrompt = false
        switch save {
        case nil: break
        case false?: proceed(pendingAction)
        case true?: await saveRequested(then: pendingAction)
        }
    }

    private func proceed(_ action: PendingAction) {
        lock()
        switch action {
        case .lock: break
        case .open: openRequested = true
        case .create: createRequested = true
        case .quit: NSApp.terminate(nil)
        case .closeWindow: NSApp.windows.first { $0.delegate is CloseGuard }?.close()
        }
    }

    /// Gives up unsaved edits and returns to the unlock screen (after `ChangedOnDisk`).
    func reopen() {
        lock()
    }

    /// Touch ID if it is set up for the database, else brings up the main window for the password.
    /// Shared by Quick Search and the browser bridge.
    func unlockInteractively(openMainWindow: () -> Void) async {
        if state == .locked, let fileURL, hasTouchID(for: fileURL) {
            await unlockWithTouchID(fileURL: fileURL)
        }
        guard state != .unlocked else { return }
        NSApp.activate()
        openMainWindow()
    }

    // MARK: SSH keys

    /// The SSH keys sheet is showing.
    var showsSSHKeys = false
    /// Entries that hold an SSH key; refreshed with the tree.
    private(set) var sshKeys: [SshKeyInfo] = []
    /// An "Add SSH key" sheet for this entry (nil entry id: the user picks one) is showing.
    var addingSSHKey: AddSSHKeyRequest?

    /// Stores the key file on the entry. `VaultError.InvalidOperation` says why a file is refused.
    func addSSHKey(entryId: String, file: URL, confirm: Bool) throws {
        let key = try Data(contentsOf: file)
        try mutate { _ = try $0.addSshKey(entryId: entryId, key: key, confirm: confirm) }
    }

    func setSSHKeyOptions(entryId: String, allowUse: Bool, confirm: Bool) throws {
        try mutate { try $0.setSshKeyOptions(entryId: entryId, allowUse: allowUse, confirm: confirm) }
    }

    /// The key stays in the entry's history.
    func removeSSHKey(entryId: String) throws {
        try mutate { try $0.removeSshKey(entryId: entryId) }
    }

    // MARK: Audit

    /// The audit sheet is showing.
    var showsAudit = false
    private(set) var auditReport: AuditReport?
    private(set) var isAuditing = false
    /// Entry id -> how often its password appears in known breaches; nil until the user checked.
    private(set) var breachCounts: [String: UInt64]?
    private(set) var isCheckingBreaches = false
    var breachCheckError: String?

    /// Opens the audit sheet and analyses the passwords (slow: off the main actor).
    func beginAudit() {
        guard let vault, !isAuditing else { return }
        showsAudit = true
        isAuditing = true
        auditReport = nil
        breachCounts = nil
        breachCheckError = nil
        Task {
            let report = await Task.detached { vault.audit() }.value
            // locked or reopened meanwhile: the result belongs to a vault that is gone
            guard self.vault === vault else { return }
            auditReport = report
            isAuditing = false
        }
    }

    /// Asks the breach service about every password, one request per distinct hash prefix.
    // ponytail: sequential requests; add a few in parallel if big databases feel slow.
    func runBreachCheck() async {
        guard let vault, !isCheckingBreaches else { return }
        isCheckingBreaches = true
        breachCheckError = nil
        defer { isCheckingBreaches = false }
        let probes = await Task.detached { vault.breachProbes() }.value
        var counts: [String: UInt64] = [:]
        do {
            for (prefix, group) in Dictionary(grouping: probes, by: \.prefix) {
                let response = try await Breach.fetchRange(prefix: prefix)
                for probe in group {
                    let n = breachCount(rangeResponse: response, suffix: probe.suffix)
                    if n > 0 { counts[probe.entryId] = n }
                }
            }
            guard self.vault === vault else { return }
            breachCounts = counts
        } catch {
            breachCheckError = error.localizedDescription
        }
    }

    /// Selects the entry in "All Entries", leaving search.
    func show(entryId: String) {
        searchText = ""
        selectedGroupId = Self.allEntriesId
        selectedEntryId = entryId
    }

    // MARK: Reading

    func reloadTree() {
        sshKeys = vault?.sshKeys() ?? []
        root = vault?.root()
        recycleBinId = vault?.recycleBinId()
    }

    /// The group is the recycle bin or inside it.
    func isInRecycleBin(groupId: String) -> Bool {
        recycleBinId.flatMap { root?.find($0) }?.find(groupId) != nil
    }

    /// Deleting this entry or group removes it for good instead of moving it to the recycle bin.
    func deletesPermanently(id: String) -> Bool {
        vault?.deletesPermanently(id: id) ?? true
    }

    var isSearching: Bool { !searchText.trimmingCharacters(in: .whitespaces).isEmpty }

    /// The entries in the middle column: search results, or the selected group's entries.
    var visibleEntries: [EntrySummary] {
        if isSearching { return searchResults }
        if selectedGroupId == Self.allEntriesId { return allEntries }
        if let section = selectedGroupId.flatMap(Section.init(rawValue:)) { return allEntries.filter(section.contains) }
        return selectedGroupId.flatMap { root?.find($0) }?.entries ?? []
    }

    /// Every entry outside the recycle bin (root entries included), sorted by title.
    var allEntries: [EntrySummary] {
        (root.map(entries(in:)) ?? []).sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
    }

    /// The group's entries and those of its subgroups, leaving out the recycle bin.
    private func entries(in group: GroupNode) -> [EntrySummary] {
        group.id == recycleBinId ? [] : group.entries + group.children.flatMap(entries(in:))
    }

    /// The list spans several groups (All Entries or an automatic section): rows name their group.
    var showsAllEntries: Bool { !isSearching && (selectedGroupId == Self.allEntriesId || Self.isSection(selectedGroupId)) }

    /// Entries matching all words of `query`; empty for a blank query or a locked database.
    func search(_ query: String) -> [EntrySummary] {
        query.trimmingCharacters(in: .whitespaces).isEmpty ? [] : vault?.search(query: query) ?? []
    }

    private func updateSearch() {
        searchResults = search(searchText)
        if let id = selectedEntryId, !visibleEntries.contains(where: { $0.id == id }) {
            selectedEntryId = nil
        }
    }

    func entry(id: String) -> EntryDetail? {
        try? vault?.entry(id: id)
    }

    /// Entries for the page's site, exact host first; empty for a locked database.
    func entriesForURL(_ url: String) -> [EntrySummary] {
        vault?.entriesForUrl(url: url) ?? []
    }

    /// Passkeys that fit a WebAuthn request from the page at `url`.
    func passkeys(url: String, rpId: String, allowIds: [String]) throws -> [PasskeyMatch] {
        guard let vault else { throw VaultError.InvalidOperation(message: "The database is locked.") }
        return try vault.passkeysForRp(origin: url, rpId: rpId, allowIds: allowIds)
    }

    /// Signs a WebAuthn assertion with the passkey of an entry; the caller asked the user first.
    func passkeyAssertion(
        entryId: String, url: String, rpId: String, clientDataHash: Data
    ) throws -> PasskeyAssertion {
        guard let vault else { throw VaultError.InvalidOperation(message: "The database is locked.") }
        return try vault.passkeyAssert(
            entryId: entryId, origin: url, rpId: rpId, clientDataHash: clientDataHash, userVerified: true)
    }

    /// Creates a passkey for a WebAuthn registration from the page at `url` as a new entry; the
    /// caller asked the user first.
    func createPasskey(url: String, rpId: String, rpName: String, userName: String, userHandle: String) throws -> PasskeyCreated {
        try mutate {
            try $0.passkeyCreate(
                origin: url, rpId: rpId, rpName: rpName, userName: userName, userHandle: userHandle, userVerified: true)
        }
    }

    /// Whether a login submitted in the browser is new, changed or already saved.
    func checkLogin(url: String, username: String, password: String, generatedId: String?) throws -> LoginCheck {
        guard let vault else { throw VaultError.InvalidOperation(message: "The database is locked.") }
        return try vault.checkLogin(url: url, username: username, password: password, generatedId: generatedId)
    }

    enum CopyField { case username, password, oneTimeCode }

    /// Copies a field of an entry (clipboard cleared after 30 s). False when the entry is gone or
    /// the field is empty: an empty username, or an entry without TOTP settings.
    func copy(_ field: CopyField, ofEntry id: String) -> Bool {
        guard let entry = entry(id: id) else { return false }
        let value: String? = switch field {
        case .username: entry.username
        case .password: entry.password
        case .oneTimeCode: (try? totp(fields: entry.customFields, unixTime: UInt64(Date.now.timeIntervalSince1970)))?.code
        }
        guard let value, !value.isEmpty else { return false }
        clipboard.copy(value)
        return true
    }

    // MARK: Editing

    func saveEntry(groupId: String, draft: EntryDraft) throws -> String {
        let id = try mutate { try $0.saveEntry(groupId: groupId, draft: draft) }
        if draft.id == nil && visibleEntries.contains(where: { $0.id == id }) { selectedEntryId = id }
        return id
    }

    /// Saves a login from the browser: a new entry, or a new password for an existing one.
    func saveLogin(_ login: LoginDraft) throws -> LoginSaved {
        try mutate { try $0.saveLogin(login: login) }
    }

    /// Adds the page a browser login was used on to the entry that already holds that login.
    func addLoginURL(entryId: String, url: String, username: String, password: String) throws -> LoginSaved {
        try mutate { try $0.addLoginUrl(entryId: entryId, url: url, username: username, password: password) }
    }

    func setEntryIcon(entryId: String, icon: EntryIcon) throws {
        try mutate { try $0.setEntryIcon(entryId: entryId, icon: icon) }
    }

    /// With `Preferences.downloadIcons` on, fetches the favicon of the entry's website in the
    /// background and makes it the icon, if the entry still has the default icon and the same URL
    /// by then. Failures are silent: the entry keeps its icon.
    func downloadIconIfDefault(entryId: String) {
        guard defaults.bool(forKey: Preferences.downloadIcons), let entry = entry(id: entryId),
              entry.icon == Self.defaultIcon, let site = Favicon.siteURL(entry.url) else { return }
        let token = attempt
        let fetch = fetchFavicon
        iconDownload = Task {
            guard let png = try? await fetch(site), token == attempt,
                  let now = self.entry(id: entryId), now.icon == Self.defaultIcon, now.url == entry.url
            else { return }
            try? setEntryIconImage(entryId: entryId, png: png)
        }
    }

    private static let defaultIcon = EntryIcon.builtin(index: 0)

    /// Set by the Download Website Icons menu command and after an import with websites: the UI
    /// asks, then calls `downloadIcons` or clears it.
    var iconOffer: IconScope?
    /// Non-nil while a bulk icon download runs.
    private(set) var iconProgress: IconProgress?
    /// Result of the last bulk icon download that finished; the UI shows and clears it.
    var iconSummary: String?
    /// The last bulk icon download; tests await it.
    @ObservationIgnored private(set) var bulkIconDownload: Task<Void, Never>?

    /// Lowercased host -> ids of the entries in `scope` (outside the recycle bin) that have the
    /// default icon and a website URL.
    func iconCandidates(_ scope: IconScope) -> [String: [String]] {
        iconWork(scope).mapValues { $0.map(\.id) }
    }

    private func iconWork(_ scope: IconScope) -> [String: [EntrySummary]] {
        let top = switch scope {
        case .database: root
        case .group(let id): isInRecycleBin(groupId: id) ? nil : root?.find(id)
        }
        var hosts: [String: [EntrySummary]] = [:]
        for entry in top.map(entries(in:)) ?? [] where entry.icon == Self.defaultIcon {
            if let host = Favicon.siteURL(entry.url)?.host()?.lowercased() { hosts[host, default: []].append(entry) }
        }
        return hosts
    }

    /// Fetches the website icon of every candidate in `scope` (one fetch per host, at most 4 at a
    /// time) and gives it to the entries that still have the default icon and the same URL, in one
    /// edit. Started by the user, so `Preferences.downloadIcons` does not apply. No-op while one runs.
    func downloadIcons(_ scope: IconScope) {
        guard vault != nil, iconProgress == nil else { return }
        let work = iconWork(scope)
        let sites = work.compactMap { host, entries in Favicon.siteURL(entries[0].url).map { (host, $0) } }
        let token = attempt
        let fetch = fetchFavicon
        iconProgress = IconProgress(done: 0, total: sites.count)
        bulkIconDownload = Task {
            var icons: [String: Data] = [:]
            var failed = 0
            await withTaskGroup(of: (String, Data?).self) { group in
                var pending = sites[...]
                for (host, site) in pending.prefix(4) { group.addTaskUnlessCancelled { (host, try? await fetch(site)) } }
                pending = pending.dropFirst(4)
                while let (host, png) = await group.next() {
                    if let png { icons[host] = png } else { failed += 1 }
                    if !Task.isCancelled { iconProgress?.done += 1 }
                    if let (next, site) = pending.popFirst() {
                        group.addTaskUnlessCancelled { (next, try? await fetch(site)) }
                    }
                }
            }
            // cancelled (by lock() too): cancelIconDownload cleared the progress already
            guard !Task.isCancelled, token == attempt else { return }
            iconProgress = nil
            let apply = work.flatMap { host, entries in
                icons[host].map { png in entries.map { ($0, png) } } ?? []
            }.filter { seen, _ in
                entry(id: seen.id).map { $0.icon == Self.defaultIcon && $0.url == seen.url } == true
            }
            var changed = 0
            if !apply.isEmpty {
                try? mutate { vault in
                    for (seen, png) in apply where (try? vault.setEntryIconImage(entryId: seen.id, png: png)) != nil {
                        changed += 1
                    }
                }
            }
            let downloaded = "\(changed) \(changed == 1 ? "icon" : "icons") downloaded"
            iconSummary = failed == 0 ? "\(downloaded)." : "\(downloaded), \(failed) \(failed == 1 ? "site" : "sites") had none."
        }
    }

    func cancelIconDownload() {
        bulkIconDownload?.cancel()
        iconProgress = nil
    }

    /// Gives the entry a custom icon from PNG data; returns the icon id.
    @discardableResult
    func setEntryIconImage(entryId: String, png: Data) throws -> String {
        try mutate { try $0.setEntryIconImage(entryId: entryId, png: png) }
    }

    /// The image of a custom icon, nil when the id is unknown or the data is no image.
    func iconImage(id: String) -> NSImage? {
        if let cached = iconCache[id] { return cached }
        guard let data = try? vault?.customIcon(id: id), let image = NSImage(data: data) else { return nil }
        iconCache[id] = image
        return image
    }

    /// Moves the entry to the recycle bin, or deletes it for good (see `deletesPermanently`).
    func deleteEntry(id: String) throws {
        try mutate { try $0.deleteEntry(id: id) }
    }

    /// Moves an entry or group out of the recycle bin to where it was deleted from.
    func restore(id: String) throws {
        try mutate { _ = try $0.restore(id: id) }
    }

    /// Drag and drop: moves an entry or group into another group.
    func moveToGroup(id: String, groupId: String) throws {
        try mutate { try $0.moveToGroup(id: id, groupId: groupId) }
    }

    func emptyRecycleBin() throws {
        try mutate { try $0.emptyRecycleBin() }
    }

    func createGroup(parentId: String, name: String) throws -> String {
        try mutate { try $0.createGroup(parentId: parentId, name: name) }
    }

    func setGroupIcon(groupId: String, icon: EntryIcon) throws {
        try mutate { try $0.setGroupIcon(groupId: groupId, icon: icon) }
    }

    func renameGroup(id: String, name: String) throws {
        try mutate { try $0.renameGroup(id: id, name: name) }
    }

    /// Like `deleteEntry`. A selected group that went to the recycle bin (or one inside it) is
    /// left for All Entries, the same as after a permanent delete.
    func deleteGroup(id: String) throws {
        let selectedInside = selectedGroupId.map { root?.find(id)?.find($0) != nil } == true
        try mutate { try $0.deleteGroup(id: id) }
        if selectedInside { selectedGroupId = Self.allEntriesId }
    }

    // MARK: Import

    /// Set by the Import menu command; the import flow asks for a file.
    var importRequested = false

    /// Reads an export for review: 1Password 1PUX, Bitwarden JSON, KeePass XML or CSV (UTF-8 or Windows
    /// Latin-1); the core tells them apart. The core reads the file itself, so a large 1PUX is never
    /// loaded into memory here.
    static func readImport(at url: URL) throws -> CsvTable {
        try OxkeyKit.readImportFile(path: url.path)
    }

    /// Imports into a new group below the root and selects that group.
    @discardableResult
    func importCSV(_ table: CsvTable, groupName: String) throws -> ImportResult {
        guard let rootId = root?.id else { throw VaultError.InvalidOperation(message: "The database is locked.") }
        let result = try mutate { try $0.importCsv(parentId: rootId, groupName: groupName, table: table) }
        selectedGroupId = result.groupId
        if !iconCandidates(.group(result.groupId)).isEmpty { iconOffer = .group(result.groupId) }
        return result
    }

    // MARK: History

    /// The entry's older versions, oldest first; empty for a locked database or a missing entry.
    func history(entryId: String) -> [HistoryVersion] {
        (try? vault?.entryHistory(id: entryId)) ?? []
    }

    /// Makes an older version current; the current one goes into the history.
    func restoreVersion(entryId: String, index: UInt32) throws {
        try mutate { try $0.restoreVersion(entryId: entryId, index: index) }
    }

    // MARK: Attachments

    /// Where Quick Look previews of attachments go: decrypted copies, each in its own folder so the
    /// file keeps its name. Deleted when the preview closes, on lock and at launch.
    static let previewDirectory = FileManager.default.temporaryDirectory
        .appendingPathComponent("Oxkey Previews", isDirectory: true)

    /// The attachment copy Quick Look shows; nil closes the preview and deletes the copies.
    var previewURL: URL? {
        didSet { if previewURL == nil { Self.removePreviews() } }
    }

    func attachmentData(entryId: String, name: String) throws -> Data {
        guard let vault else { throw VaultError.InvalidOperation(message: "The database is locked.") }
        return try vault.attachment(entryId: entryId, name: name)
    }

    /// Attaches the files under their names, replacing attachments with the same name. All files
    /// are read first, so an unreadable one attaches nothing.
    func addAttachments(entryId: String, files: [URL]) throws {
        let loaded = try files.map { ($0.lastPathComponent, try Data(contentsOf: $0)) }
        for (name, data) in loaded {
            try mutate { try $0.addAttachment(entryId: entryId, name: name, data: data) }
        }
    }

    /// The attachment stays in the entry's history.
    func removeAttachment(entryId: String, name: String) throws {
        try mutate { try $0.removeAttachment(entryId: entryId, name: name) }
    }

    /// Opens Quick Look on a copy of the attachment, readable only by this user.
    func preview(entryId: String, name: String) throws {
        let data = try attachmentData(entryId: entryId, name: name)
        let dir = Self.previewDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let url = dir.appendingPathComponent(Self.fileName(for: name))
        guard FileManager.default.createFile(atPath: url.path, contents: data, attributes: [.posixPermissions: 0o600]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        previewURL = url
    }

    /// A file name for an attachment name from the database, which another app may have written:
    /// no folders, no "..".
    static func fileName(for attachmentName: String) -> String {
        let last = attachmentName.split(separator: "/").last.map(String.init) ?? ""
        return last.isEmpty || last == "." || last == ".." ? "Attachment" : last
    }

    static func removePreviews() {
        try? FileManager.default.removeItem(at: previewDirectory)
    }

    private func mutate<T>(_ body: (Vault) throws -> T) throws -> T {
        guard let vault else { throw VaultError.InvalidOperation(message: "The database is locked.") }
        // edits are fine during a save: the core saves a snapshot and stays dirty for the next one
        let result = try body(vault)
        reloadTree()
        isDirty = vault.isDirty()
        reconcileSelection()
        updateSearch()
        autoSave()
        return result
    }

    /// Keeps the group selection inside the tree: a deleted group falls back to All Entries. A deleted
    /// or moved entry is deselected by `updateSearch`, which also covers the group's entry list.
    private func reconcileSelection() {
        guard let root, selectedGroupId != Self.allEntriesId, !Self.isSection(selectedGroupId),
              selectedGroupId.flatMap({ root.find($0) }) == nil else { return }
        let searching = searchText
        selectedGroupId = Self.allEntriesId
        searchText = searching
    }

    func beginNewEntry() {
        guard state == .unlocked, editor == nil, let group = selectedGroupId.flatMap({ $0 == Self.allEntriesId || Self.isSection($0) ? nil : $0 }) ?? root?.id else { return }
        editor = EditorRequest(groupId: group, entry: nil)
    }

    func beginEditSelected() {
        guard state == .unlocked, editor == nil, let id = selectedEntryId, let entry = entry(id: id) else { return }
        editor = EditorRequest(groupId: entry.groupId, entry: entry)
    }

    // MARK: Saving

    /// Cmd+S and the Save button: asks first for a KDBX 3.1 database, then saves.
    func saveRequested(then action: PendingAction? = nil) async {
        guard state == .unlocked, !isSaving else { return }
        if vault?.needsFormatUpgrade() == true {
            // a repeated plain Save keeps the continuation of the prompt that is still pending
            if let action { upgradeThen = action }
            // Present only after a closing alert (the Save / Discard / Cancel prompt) is gone, and
            // always as a false -> true change, so a stale `true` cannot swallow a repeated Cmd+S.
            pendingUpgradePrompt = false
            try? await Task.sleep(for: .milliseconds(300))
            guard state == .unlocked, !isSaving else {
                upgradeThen = nil
                return
            }
            pendingUpgradePrompt = true
            return
        }
        await saveReporting(then: action)
    }

    /// Answer of the KDBX 4 upgrade confirmation. Cancel writes nothing.
    func resolveUpgradePrompt(upgrade: Bool) async {
        pendingUpgradePrompt = false
        defer { upgradeThen = nil }
        guard upgrade, let vault else { return }
        vault.upgradeFormat()
        isDirty = vault.isDirty()
        await saveReporting(then: upgradeThen)
    }

    // MARK: Auto-save

    private var canAutoSave: Bool {
        defaults.bool(forKey: Preferences.autoSave) && state == .unlocked && vault?.needsFormatUpgrade() == false
    }

    /// After every edit. A save already running picks the edit up when it finishes.
    private func autoSave() {
        guard canAutoSave, !isSaving else { return }
        Task { await saveReporting(then: nil) }
    }

    private func saveReporting(then action: PendingAction?) async {
        do {
            // Continue only after a real save of the still-current session.
            guard try await save() else { return }
        } catch {
            // already published in actionError; the user decides what happens next
            afterSave = nil
            return
        }
        let next = action ?? afterSave
        afterSave = nil
        if isDirty {
            // edited while the save ran: save again, or ask, before continuing
            if canAutoSave {
                await saveReporting(then: next)
            } else if let next {
                pendingAction = next
                pendingUnsavedPrompt = true
            }
            return
        }
        if let next { proceed(next) }
    }

    /// Writes the database back to its file. Throws (and publishes `actionError`) on failure, e.g.
    /// `ChangedOnDisk`, in which case nothing was written. Returns true only if the file was
    /// written for the current session (false: nothing to do, or the session was locked meanwhile).
    @discardableResult
    func save() async throws -> Bool {
        guard let vault, !isSaving else { return false }
        isSaving = true
        let token = attempt
        defer { if token == attempt { isSaving = false } }
        let merged: Bool
        do {
            // save() runs the KDF: keep it off the main actor.
            merged = try await Task.detached { try vault.save() }.value
        } catch {
            guard token == attempt else { throw error }
            actionError = Self.message(for: error)
            changedOnDisk = (error as? VaultError) == .ChangedOnDisk
            saveFailed = true
            throw error
        }
        guard token == attempt else { return false }
        if merged {
            // the save took in another app's changes to the file
            reloadTree()
            reconcileSelection()
            updateSearch()
        }
        isDirty = vault.isDirty()
        lastSaved = .now
        shareWithAutoFill()
        return true
    }

    /// The change-master-key sheet is showing.
    var showsCredentials = false

    /// Replaces password and key file and writes the file right away (the KDF runs off the main
    /// actor). Touch ID, if set up, is updated to the new credentials. Returns an error message
    /// for the sheet, nil on success; on failure the old credentials stay in effect.
    func changeCredentials(password: String, keyfileURL: URL?) async -> String? {
        guard let vault, let fileURL, !isSaving else { return nil }
        isSaving = true
        let token = attempt
        defer { if token == attempt { isSaving = false } }
        let keyPath = keyfileURL?.path
        do {
            try await Task.detached {
                try vault.changeCredentials(password: password.isEmpty ? nil : password, keyfilePath: keyPath)
            }.value
        } catch {
            return Self.message(for: error)
        }
        guard token == attempt else { return nil }
        isDirty = vault.isDirty()
        lastSaved = .now
        shareWithAutoFill()
        if hasTouchID(for: fileURL) {
            do {
                try touchID.store(.init(password: password, keyfilePath: keyPath), for: fileURL)
            } catch {
                touchID.remove(for: fileURL)
                actionError = "The master key changed, but Touch ID could not be updated and was turned off: \(error.localizedDescription)"
            }
        }
        return nil
    }

    /// The encryption sheet is showing.
    var showsEncryption = false

    /// How the open database is encrypted; nil while locked.
    func encryptionSettings() -> EncryptionSettings? { vault?.encryptionSettings() }

    /// True if the database is still KDBX 3.1, which has no Argon2 (save it once to upgrade).
    var needsFormatUpgrade: Bool { vault?.needsFormatUpgrade() == true }

    /// Re-encrypts the database with these settings and saves right away (the KDF runs off the
    /// main actor). Returns an error message for the sheet, nil on success; on failure the old
    /// settings stay in effect.
    func changeEncryption(_ settings: EncryptionSettings) async -> String? {
        guard let vault, !isSaving else { return nil }
        isSaving = true
        let token = attempt
        defer { if token == attempt { isSaving = false } }
        do {
            try await Task.detached { try vault.setEncryption(settings: settings) }.value
        } catch {
            return Self.message(for: error)
        }
        guard token == attempt else { return nil }
        isDirty = vault.isDirty()
        lastSaved = .now
        shareWithAutoFill()
        return nil
    }

    /// Gives the AutoFill extension the file as now on disk and the current suggestions, in the
    /// background. A failure keeps the previous copy; AutoFill then offers older data.
    private func shareWithAutoFill() {
        guard let autoFill, let vault, let fileURL else { return }
        let identities = vault.credentialIdentities()
        let previous = autoFillSharing
        autoFillSharing = Task {
            // one at a time, so an older file never replaces a newer copy
            await previous?.value
            try? await autoFill.publish(database: fileURL, identities: identities)
        }
    }

    /// Text of the error alert; after ChangedOnDisk it says that reopening drops the edits.
    var actionAlertMessage: String {
        guard let actionError else { return "" }
        return changedOnDisk ? "\(actionError) \(Self.reopenWarning)" : actionError
    }

    /// Shows a failed edit as an alert.
    func report(_ error: Error) {
        actionError = Self.message(for: error)
        changedOnDisk = false
        saveFailed = false
    }

    /// Asks where to put a copy of the database as it is in memory (File > Save a Copy…, and the
    /// failed-save alert). Meant for the case where `save()` cannot write the original.
    func chooseCopyLocation() {
        let panel = NSSavePanel()
        panel.title = "Save a Copy"
        // No allowedContentTypes: see UnlockView.chooseNewFile.
        let name = fileURL?.deletingPathExtension().lastPathComponent ?? "Passwords"
        panel.nameFieldStringValue = "\(name) copy.kdbx"
        panel.directoryURL = fileURL?.deletingLastPathComponent()
        guard panel.runModal() == .OK, let url = panel.url else { return }
        Task { await saveCopy(to: url) }
    }

    /// Writes the database as it is in memory to `url`; the open database, its file and its dirty
    /// state stay as they are. Refuses the database's own file, because that would skip the
    /// check for changes by other apps.
    func saveCopy(to url: URL) async {
        guard let vault else { return }
        if url.standardizedFileURL.resolvingSymlinksInPath() == fileURL?.standardizedFileURL.resolvingSymlinksInPath() {
            report(VaultError.InvalidOperation(message: "Choose a different file. Save writes the open database itself."))
            return
        }
        do {
            // to_bytes() runs the KDF: keep it off the main actor.
            let data = try await Task.detached { try vault.toBytes() }.value
            try data.write(to: url, options: .atomic)
            try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
        } catch {
            report(error)
        }
    }

    static func message(for error: Error) -> String {
        guard let error = error as? VaultError else { return error.localizedDescription }
        switch error {
        case .WrongCredentials: return "Wrong password or key file"
        case .InvalidFile: return "Not a valid KeePass database"
        case .Io(let message): return "Could not read or write the file: \(message)"
        case .NotFound: return "The item no longer exists."
        case .InvalidOperation(let message): return message
        case .ChangedOnDisk: return changedOnDiskMessage
        }
    }
}
