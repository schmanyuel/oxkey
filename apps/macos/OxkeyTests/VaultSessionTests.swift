import AppKit
import XCTest
import OxkeyKit
@testable import Oxkey

@MainActor
final class VaultSessionTests: XCTestCase {
    func testUnlockWithFixtureLoadsTree() async {
        let session = VaultSession(defaults: testDefaults())
        await session.unlock(fileURL: fixture, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.state, .unlocked)
        XCTAssertNil(session.errorMessage)
        XCTAssertNotNil(session.root)
        let id = session.root?.children.first?.entries.first(where: { $0.title == "Ünïcødé 🔑" })?.id
        XCTAssertNotNil(id)
        XCTAssertEqual(session.entry(id: id!)?.title, "Ünïcødé 🔑")
        XCTAssertNil(session.entry(id: "nope"))
    }

    func testWrongPasswordSetsMessage() async {
        let session = VaultSession(defaults: testDefaults())
        await session.unlock(fileURL: fixture, password: "wrong", keyfileURL: nil)
        XCTAssertEqual(session.state, .locked)
        XCTAssertEqual(session.errorMessage, "Wrong password or key file")
        XCTAssertNil(session.root)
    }

    func testPasswordPromptNotDueWithoutStamp() {
        let defaults = testDefaults()
        let session = VaultSession(defaults: defaults)
        XCTAssertFalse(session.passwordPromptDue(for: fixture))
        // a database seen for the first time starts its interval now
        XCTAssertNotNil(defaults.dictionary(forKey: Preferences.passwordUnlocks)?[fixture.path])
    }

    func testPasswordPromptDueAfterInterval() {
        let session = VaultSession(defaults: testDefaults())
        XCTAssertFalse(session.passwordPromptDue(for: fixture))
        XCTAssertFalse(session.passwordPromptDue(for: fixture, now: .now.addingTimeInterval(6 * 86_400)))
        XCTAssertTrue(session.passwordPromptDue(for: fixture, now: .now.addingTimeInterval(8 * 86_400)))
    }

    func testPasswordPromptNeverDueWhenOff() {
        let defaults = testDefaults()
        defaults.set(0, forKey: Preferences.passwordPromptDays)
        let session = VaultSession(defaults: defaults)
        XCTAssertFalse(session.passwordPromptDue(for: fixture))
        XCTAssertFalse(session.passwordPromptDue(for: fixture, now: .now.addingTimeInterval(400 * 86_400)))
    }

    func testPasswordUnlockRestartsInterval() async {
        let session = VaultSession(defaults: testDefaults())
        XCTAssertFalse(session.passwordPromptDue(for: fixture))
        XCTAssertTrue(session.passwordPromptDue(for: fixture, now: .now.addingTimeInterval(10 * 86_400)))
        await session.unlock(fileURL: fixture, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.state, .unlocked)
        XCTAssertFalse(session.passwordPromptDue(for: fixture, now: .now.addingTimeInterval(86_400)))
    }

    func testAuditProducesReportAndLockClearsIt() async throws {
        let session = await unlocked(fixture)
        session.beginAudit()
        XCTAssertTrue(session.showsAudit)
        for _ in 0..<100 where session.auditReport == nil { try await Task.sleep(for: .milliseconds(50)) }
        XCTAssertNotNil(session.auditReport)
        XCTAssertFalse(session.isAuditing)
        session.lock()
        XCTAssertNil(session.auditReport)
        XCTAssertFalse(session.showsAudit)
    }

    func testShowEntrySelectsItInAllEntriesAndLeavesSearch() async throws {
        let session = await unlocked(fixture)
        let id = try XCTUnwrap(session.allEntries.first?.id)
        session.searchText = "something"
        session.selectedGroupId = session.root?.children.first?.id
        session.show(entryId: id)
        XCTAssertEqual(session.searchText, "")
        XCTAssertEqual(session.selectedGroupId, VaultSession.allEntriesId)
        XCTAssertEqual(session.selectedEntryId, id)
    }

    func testInvalidFileSetsMessage() async {
        let garbage = fixture.deletingLastPathComponent().appendingPathComponent("garbage.kdbx")
        let session = VaultSession(defaults: testDefaults())
        await session.unlock(fileURL: garbage, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.errorMessage, "Not a valid KeePass database")
    }

    func testLockDropsVault() async {
        let session = VaultSession(defaults: testDefaults())
        await session.unlock(fileURL: fixture, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.state, .unlocked)
        let id = session.root?.children.first?.entries.first?.id
        XCTAssertNotNil(id)
        XCTAssertNotNil(session.entry(id: id!))
        session.selectedEntryId = id
        session.lock()
        XCTAssertNil(session.root)
        XCTAssertEqual(session.state, .locked)
        XCTAssertNil(session.selectedEntryId)
        XCTAssertNil(session.entry(id: id!))
    }

    func testLockDuringUnlockDiscardsResult() async {
        let session = VaultSession(defaults: testDefaults())
        let unlocking = Task { await session.unlock(fileURL: fixture, password: "weakbox-test", keyfileURL: nil) }
        while session.state != .unlocking { await Task.yield() }
        session.lock()
        await unlocking.value
        XCTAssertEqual(session.state, .locked)
        XCTAssertNil(session.root)
        XCTAssertNil(session.errorMessage)
    }

    func testCreateOpensEmptyDatabaseThatReopens() async throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
        let url = dir.appendingPathComponent("Family.kdbx")

        let session = VaultSession(defaults: testDefaults())
        await session.create(fileURL: url, password: "", keyfileURL: nil)
        XCTAssertEqual(session.state, .locked)
        XCTAssertNotNil(session.errorMessage)
        XCTAssertFalse(FileManager.default.fileExists(atPath: url.path))

        await session.create(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.state, .unlocked)
        XCTAssertEqual(session.fileURL, url)
        XCTAssertEqual(session.root?.name, "Family")
        XCTAssertEqual(session.selectedGroupId, VaultSession.allEntriesId)
        XCTAssertFalse(session.isDirty)

        session.lock()
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.state, .unlocked)
    }

    func testChangeCredentialsAddsGeneratedKeyfile() async throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
        let url = dir.appendingPathComponent("Keys.kdbx")
        let keyfile = dir.appendingPathComponent("Keys.keyx")
        try generateKeyfile(path: keyfile.path)

        let session = VaultSession(defaults: testDefaults())
        await session.create(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        let error = await session.changeCredentials(password: "new-pw", keyfileURL: keyfile)
        XCTAssertNil(error)
        XCTAssertFalse(session.isDirty)

        session.lock()
        await session.unlock(fileURL: url, password: "new-pw", keyfileURL: nil)
        XCTAssertEqual(session.state, .locked, "key file is now required")
        await session.unlock(fileURL: url, password: "new-pw", keyfileURL: keyfile)
        XCTAssertEqual(session.state, .unlocked)

        let refused = await session.changeCredentials(password: "", keyfileURL: nil)
        XCTAssertNotNil(refused)
    }

    func testChangeEncryptionRewritesTheFileAndSurvivesReopen() async throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
        let url = dir.appendingPathComponent("Enc.kdbx")

        let session = VaultSession(defaults: testDefaults())
        await session.create(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.encryptionSettings()?.memoryMib, 64)

        let wanted = EncryptionSettings(cipher: .chaCha20, kdf: .argon2id, iterations: 3, memoryMib: 16, parallelism: 2)
        let error = await session.changeEncryption(wanted)
        XCTAssertNil(error)
        XCTAssertFalse(session.isDirty)

        session.lock()
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.state, .unlocked)
        XCTAssertEqual(session.encryptionSettings(), wanted)

        let refused = await session.changeEncryption(
            EncryptionSettings(cipher: .aes256, kdf: .argon2id, iterations: 0, memoryMib: 16, parallelism: 2))
        XCTAssertNotNil(refused)
        XCTAssertEqual(session.encryptionSettings(), wanted)
    }

    func testUnlockOpensAllEntries() async throws {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: dir) }
        let url = dir.appendingPathComponent("Nested.kdbx")

        let session = VaultSession(defaults: testDefaults())
        await session.create(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        let root = try XCTUnwrap(session.root)
        let work = try session.createGroup(parentId: root.id, name: "Work")
        let id = try session.saveEntry(groupId: work, draft: EntryDraft(
            id: nil, title: "GitHub", username: "bob", password: "pw", url: "", notes: ""))
        try await session.save()

        // opens on All Entries with nothing selected: the idle screen shows
        session.lock()
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.selectedGroupId, VaultSession.allEntriesId)
        XCTAssertNil(session.selectedEntryId)
        XCTAssertNotNil(session.entry(id: id))
    }

    func testExtraUrlsRoundTripAndStayOutOfCustomFields() async throws {
        let session = await unlocked(try tempCopy())
        let root = try XCTUnwrap(session.root)
        let id = try session.saveEntry(groupId: root.id, draft: EntryDraft(
            id: nil, title: "Multi", username: "", password: "", url: "https://a.example", notes: "",
            extraUrls: ["https://b.example", " androidapp://dev.b ", "https://b.example"]))
        let e = try XCTUnwrap(session.entry(id: id))
        XCTAssertEqual(e.extraUrls, ["https://b.example", "androidapp://dev.b"])
        XCTAssertFalse(e.customFields.filter { !isExtraUrlKey(key: $0.key) }.contains { $0.key.hasPrefix("KP2A_URL") })
    }

    func testAllEntriesIncludesRootEntriesAndSkipsRecycleBin() async throws {
        let session = await unlocked(try tempCopy())
        let root = try XCTUnwrap(session.root)
        let inRoot = try session.saveEntry(groupId: root.id, draft: EntryDraft(
            id: nil, title: "Aaa Root", username: "", password: "", url: "", notes: ""))
        let doomed = try XCTUnwrap(session.allEntries.first { $0.id != inRoot })
        try session.deleteEntry(id: doomed.id)
        session.selectedGroupId = VaultSession.allEntriesId
        let titles = session.visibleEntries.map(\.title)
        XCTAssertTrue(session.visibleEntries.contains { $0.id == inRoot })
        XCTAssertFalse(session.visibleEntries.contains { $0.id == doomed.id })
        XCTAssertEqual(titles, titles.sorted { $0.localizedStandardCompare($1) == .orderedAscending })
    }

    func testNewEntryFromAllEntriesGoesToRootAndIsSelected() async throws {
        let session = await unlocked(try tempCopy())
        session.selectedGroupId = VaultSession.allEntriesId
        session.beginNewEntry()
        XCTAssertEqual(session.editor?.groupId, session.root?.id)
        let id = try session.saveEntry(groupId: try XCTUnwrap(session.editor?.groupId), draft: EntryDraft(
            id: nil, title: "New", username: "", password: "", url: "", notes: ""))
        XCTAssertEqual(session.selectedEntryId, id)
        XCTAssertEqual(session.selectedGroupId, VaultSession.allEntriesId)
    }

    func testAutomaticSectionsStaySelectedAndNewEntriesGoToRoot() async throws {
        let session = await unlocked(try tempCopy())
        let root = try XCTUnwrap(session.root)
        session.selectedGroupId = VaultSession.Section.sshKeys.rawValue
        XCTAssertTrue(session.visibleEntries.isEmpty)
        _ = try session.saveEntry(groupId: root.id, draft: EntryDraft(
            id: nil, title: "Edit", username: "", password: "", url: "", notes: ""))
        XCTAssertEqual(session.selectedGroupId, VaultSession.Section.sshKeys.rawValue)
        session.beginNewEntry()
        XCTAssertEqual(session.editor?.groupId, root.id)
    }

    func testDeletedGroupFallsBackToAllEntries() async throws {
        let session = await unlocked(try tempCopy())
        let group = try session.createGroup(parentId: try XCTUnwrap(session.root?.id), name: "Temp")
        session.selectedGroupId = group
        try session.deleteGroup(id: group)
        XCTAssertEqual(session.selectedGroupId, VaultSession.allEntriesId)
    }

    func testMoveToGroupMovesEntryAndMarksDirty() async throws {
        let session = await unlocked(try tempCopy())
        let root = try XCTUnwrap(session.root?.id)
        let group = try session.createGroup(parentId: root, name: "Temp")
        let entry = try XCTUnwrap(session.allEntries.first)
        try session.moveToGroup(id: entry.id, groupId: group)
        XCTAssertEqual(session.entry(id: entry.id)?.groupId, group)
        XCTAssertThrowsError(try session.moveToGroup(id: group, groupId: group))
    }

    func testSetGroupIcon() async throws {
        let session = await unlocked(try tempCopy())
        let group = try XCTUnwrap(session.root?.children.first?.id)
        try session.setGroupIcon(groupId: group, icon: .builtin(index: 62))
        XCTAssertEqual(session.root?.find(group)?.icon, .builtin(index: 62))
        XCTAssertTrue(session.isDirty)
    }

    // MARK: Editing and saving (always on temp copies, never the committed fixtures)

    func testSearchShowsHitsAndFollowsEdits() async throws {
        let session = await unlocked(try tempCopy())
        session.searchText = "mail"
        XCTAssertTrue(session.isSearching)
        XCTAssertEqual(session.visibleEntries.map(\.title), ["Work Mail"])
        let id = session.visibleEntries[0].id
        session.selectedEntryId = id

        // an edit that stops matching removes the hit and its selection
        let e = try XCTUnwrap(session.entry(id: id))
        _ = try session.saveEntry(groupId: e.groupId, draft: EntryDraft(
            id: id, title: "Work Inbox", username: "bob", password: e.password, url: "", notes: ""))
        XCTAssertTrue(session.visibleEntries.isEmpty)
        XCTAssertNil(session.selectedEntryId)

        // picking a group ends the search; locking clears it
        session.searchText = "bank"
        XCTAssertEqual(session.visibleEntries.map(\.title), ["Bank Login"])
        session.selectedGroupId = session.root?.children.first?.id
        XCTAssertEqual(session.searchText, "")
        XCTAssertFalse(session.visibleEntries.contains { $0.title == "Bank Login" })
        session.searchText = "bank"
        session.lock()
        XCTAssertEqual(session.searchText, "")
        XCTAssertTrue(session.visibleEntries.isEmpty)
    }

    // MARK: Touch ID (storing and removing only: reading needs a real fingerprint)

    private func testTouchIDStore() -> TouchIDStore {
        var store = TouchIDStore()
        store.service = "dev.oxkey.Oxkey.touch-id.tests.\(UUID().uuidString)"
        return store
    }

    func testTouchIDStoreAddsAndRemovesWithoutPrompt() throws {
        try XCTSkipUnless(TouchIDStore.isAvailable, "no Touch ID on this Mac")
        let store = testTouchIDStore()
        let db = URL(fileURLWithPath: "/tmp/oxkey-touchid-test.kdbx")
        addTeardownBlock { store.remove(for: db) }
        XCTAssertFalse(store.hasCredential(for: db))
        try store.store(.init(password: "pw", keyfilePath: nil), for: db)
        XCTAssertTrue(store.hasCredential(for: db))
        try store.store(.init(password: "pw2", keyfilePath: "/k.keyx"), for: db) // replaces
        XCTAssertTrue(store.hasCredential(for: db))
        store.remove(for: db)
        XCTAssertFalse(store.hasCredential(for: db))
    }

    func testUnlockRemembersAndForgetsTouchID() async throws {
        try XCTSkipUnless(TouchIDStore.isAvailable, "no Touch ID on this Mac")
        let url = try tempCopy()
        let store = testTouchIDStore()
        addTeardownBlock { store.remove(for: url) }
        let session = VaultSession(touchID: store, defaults: testDefaults())

        await session.unlock(fileURL: url, password: "wrong", keyfileURL: nil, rememberTouchID: true)
        XCTAssertFalse(session.hasTouchID(for: url)) // only a successful unlock stores
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil, rememberTouchID: true)
        XCTAssertEqual(session.state, .unlocked)
        XCTAssertNil(session.actionError)
        XCTAssertTrue(session.hasTouchID(for: url))

        session.lock()
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil) // nil: unchanged
        XCTAssertTrue(session.hasTouchID(for: url))
        session.lock()
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil, rememberTouchID: false)
        XCTAssertFalse(session.hasTouchID(for: url))
    }

    func testForgetTouchIDRemovesStoredCredentials() async throws {
        try XCTSkipUnless(TouchIDStore.isAvailable, "no Touch ID on this Mac")
        let url = try tempCopy()
        let store = testTouchIDStore()
        addTeardownBlock { store.remove(for: url) }
        let session = VaultSession(touchID: store, defaults: testDefaults())
        try store.store(.init(password: "weakbox-test", keyfilePath: nil), for: url)
        XCTAssertTrue(session.hasTouchID(for: url))

        session.forgetTouchID(for: url)
        XCTAssertFalse(session.hasTouchID(for: url))
    }

    /// Another app changes the file in a way the save cannot merge (it no longer opens), so it
    /// refuses with `ChangedOnDisk`.
    private func damageOnDisk(_ url: URL) throws {
        let data = try Data(contentsOf: url)
        try data.prefix(data.count / 2).write(to: url)
    }

    func testRemembersLastDatabaseForNextLaunch() async throws {
        let url = try tempCopy()
        let defaults = testDefaults()
        XCTAssertNil(VaultSession(defaults: defaults).fileURL)

        let session = VaultSession(defaults: defaults)
        await session.unlock(fileURL: fixture, password: "wrong", keyfileURL: nil)
        XCTAssertNil(VaultSession(defaults: defaults).fileURL) // only a successful open is remembered
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(VaultSession(defaults: defaults).fileURL?.path, url.path)

        // no Touch ID set up: the launch offer does nothing
        let next = VaultSession(touchID: testTouchIDStore(), defaults: defaults)
        await next.offerTouchIDAtLaunch()
        XCTAssertEqual(next.state, .locked)
        XCTAssertNil(next.errorMessage)

        try FileManager.default.removeItem(at: url)
        XCTAssertNil(VaultSession(defaults: defaults).fileURL)
    }

    func testSharesDatabaseWithAutoFillAfterOpenAndSave() async throws {
        let url = try tempCopy()
        let shareDir = url.deletingLastPathComponent().appendingPathComponent("autofill")
        let share = AutoFillShare(directory: shareDir)
        XCTAssertNil(share.load())

        let session = VaultSession(autoFill: share, defaults: testDefaults())
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        await session.autoFillSharing?.value
        var shared = try XCTUnwrap(share.load())
        XCTAssertEqual(shared.source.path, url.path)
        XCTAssertEqual(shared.database, try Data(contentsOf: url))

        _ = try session.createGroup(parentId: XCTUnwrap(session.root?.id), name: "New")
        try await session.save()
        await session.autoFillSharing?.value
        shared = try XCTUnwrap(share.load())
        XCTAssertEqual(shared.database, try Data(contentsOf: url))
        let vault = try Vault.openBytes(data: shared.database, password: "weakbox-test", keyfile: nil)
        XCTAssertTrue(vault.root().children.contains { $0.name == "New" })
    }

    func testQuickSearchCopiesFieldsOfHits() async throws {
        let pb = NSPasteboard(name: .init(UUID().uuidString))
        let session = VaultSession(clipboard: Clipboard(pasteboard: pb), defaults: testDefaults())
        XCTAssertTrue(session.search("mail").isEmpty) // locked
        await session.unlock(fileURL: fixture, password: "weakbox-test", keyfileURL: nil)
        XCTAssertTrue(session.search("  ").isEmpty)
        let hit = try XCTUnwrap(session.search("work mail").first)
        XCTAssertEqual(session.searchText, "") // the main window's search stays as it was

        XCTAssertTrue(session.copy(.password, ofEntry: hit.id))
        XCTAssertEqual(pb.string(forType: .string), "mail-pass-1")
        XCTAssertTrue(session.copy(.username, ofEntry: hit.id))
        XCTAssertEqual(pb.string(forType: .string), "alice@example.com")
        XCTAssertFalse(session.copy(.oneTimeCode, ofEntry: hit.id)) // no TOTP settings
        XCTAssertFalse(session.copy(.password, ofEntry: "gone"))
        XCTAssertEqual(pb.string(forType: .string), "alice@example.com")
    }

    func testEditorSavesCustomFields() async throws {
        let url = try tempCopy()
        let session = await unlocked(url)
        let hit = try XCTUnwrap(session.search("bank login").first)
        let entry = try XCTUnwrap(session.entry(id: hit.id))
        var edited = draft(entry, title: entry.title)
        edited.customFields = [CustomField(key: "PIN", value: "1111", protected: true)]
        _ = try session.saveEntry(groupId: entry.groupId, draft: edited)
        XCTAssertEqual(session.entry(id: hit.id)?.customFields.map(\.key), ["PIN"])
        XCTAssertEqual(session.entry(id: hit.id)?.customFields.first?.value, "1111")

        edited.customFields = [CustomField(key: "Password", value: "x", protected: false)]
        XCTAssertThrowsError(try session.saveEntry(groupId: entry.groupId, draft: edited))
        XCTAssertEqual(session.entry(id: hit.id)?.customFields.map(\.key), ["PIN"])
    }

    func testEditorTagsSaveSearchAndStayWhenUnchanged() async throws {
        let session = await unlocked(try tempCopy())
        let hit = try XCTUnwrap(session.search("bank login").first)
        let entry = try XCTUnwrap(session.entry(id: hit.id))
        var edited = draft(entry, title: entry.title)
        edited.tags = ["a, b"]
        _ = try session.saveEntry(groupId: entry.groupId, draft: edited)
        XCTAssertEqual(session.entry(id: hit.id)?.tags, ["a", "b"])

        session.searchText = "a"
        XCTAssertTrue(session.visibleEntries.contains { $0.id == hit.id })

        // the editor sends nil for an untouched Tags field
        edited.tags = nil
        edited.notes = "changed"
        _ = try session.saveEntry(groupId: entry.groupId, draft: edited)
        XCTAssertEqual(session.entry(id: hit.id)?.tags, ["a", "b"])
    }

    private func draft(_ entry: EntryDetail, title: String) -> EntryDraft {
        EntryDraft(id: entry.id, title: title, username: entry.username, password: entry.password, url: entry.url, notes: entry.notes)
    }

    func testEditMarksDirtyAndSaveClears() async throws {
        let url = try tempCopy()
        let session = await unlocked(url)
        XCTAssertFalse(session.isDirty)
        let email = try XCTUnwrap(session.root?.children.first(where: { $0.name == "Email" }))
        let entry = try XCTUnwrap(session.entry(id: email.entries[0].id))
        _ = try session.saveEntry(groupId: email.id, draft: draft(entry, title: "Renamed Mail"))
        XCTAssertTrue(session.isDirty)
        XCTAssertTrue(session.root?.find(email.id)?.entries.contains { $0.title == "Renamed Mail" } == true)

        try await session.save()
        XCTAssertFalse(session.isDirty)
        XCTAssertNil(session.actionError)

        let reopened = await unlocked(url)
        XCTAssertTrue(reopened.root?.find(email.id)?.entries.contains { $0.title == "Renamed Mail" } == true)
    }

    func testSaveMergesChangesFromAnotherApp() async throws {
        let url = try tempCopy()
        let session = await unlocked(url)
        let rootId = try XCTUnwrap(session.root?.id)

        // another app adds an entry to the same file
        let other = try Vault.open(path: url.path, password: "weakbox-test", keyfilePath: nil)
        _ = try other.saveEntry(groupId: rootId, draft: EntryDraft(
            id: nil, title: "From elsewhere", username: "", password: "", url: "", notes: ""))
        _ = try other.save()

        let email = try XCTUnwrap(session.root?.children.first(where: { $0.name == "Email" }))
        let entry = try XCTUnwrap(session.entry(id: email.entries[0].id))
        _ = try session.saveEntry(groupId: email.id, draft: draft(entry, title: "Renamed Mail"))
        try await session.save()

        XCTAssertNil(session.actionError)
        XCTAssertFalse(session.isDirty)
        XCTAssertTrue(session.root?.entries.contains { $0.title == "From elsewhere" } == true)
        XCTAssertTrue(session.root?.find(email.id)?.entries.contains { $0.title == "Renamed Mail" } == true)
    }

    func testGroupEditsAndSelectionFollowTree() async throws {
        let session = await unlocked(try tempCopy())
        let root = try XCTUnwrap(session.root)
        let email = try XCTUnwrap(root.children.first(where: { $0.name == "Email" }))
        let banking = try XCTUnwrap(root.children.first(where: { $0.name == "Banking" }))

        let newId = try session.createGroup(parentId: root.id, name: "Social")
        try session.renameGroup(id: newId, name: "Social Media")
        XCTAssertEqual(session.root?.find(newId)?.name, "Social Media")
        XCTAssertTrue(session.isDirty)

        // changing the group drops the entry selection
        session.selectedGroupId = email.id
        session.selectedEntryId = email.entries[0].id
        session.selectedGroupId = banking.id
        XCTAssertNil(session.selectedEntryId)

        // deleting the selected entry clears the selection
        session.selectedEntryId = banking.entries[0].id
        try session.deleteEntry(id: banking.entries[0].id)
        XCTAssertNil(session.selectedEntryId)

        // deleting the selected group falls back to All Entries; the root itself cannot be deleted
        session.selectedGroupId = banking.id
        session.selectedEntryId = nil
        try session.deleteGroup(id: banking.id)
        XCTAssertEqual(session.selectedGroupId, VaultSession.allEntriesId)
        XCTAssertThrowsError(try session.deleteGroup(id: root.id))
    }

    func testRecycleBin() async throws {
        let session = await unlocked(try tempCopy())
        let visa = try XCTUnwrap(session.search("visa").first)
        XCTAssertNil(session.recycleBinId)
        XCTAssertFalse(session.deletesPermanently(id: visa.id))

        try session.deleteEntry(id: visa.id)
        let bin = try XCTUnwrap(session.recycleBinId)
        XCTAssertEqual(session.root?.find(bin)?.entries.map(\.id), [visa.id])
        XCTAssertTrue(session.isInRecycleBin(groupId: bin))
        XCTAssertFalse(session.isInRecycleBin(groupId: try XCTUnwrap(session.root?.id)))
        XCTAssertTrue(session.deletesPermanently(id: visa.id))

        try session.restore(id: visa.id)
        XCTAssertEqual(session.entry(id: visa.id)?.title, "Visa")
        XCTAssertEqual(session.root?.find(bin)?.entries.count, 0)

        try session.deleteEntry(id: visa.id)
        try session.emptyRecycleBin()
        XCTAssertNil(session.entry(id: visa.id))
    }

    func testAttachments() async throws {
        let session = await unlocked(try tempCopy())
        let bank = try XCTUnwrap(session.search("bank login").first).id
        XCTAssertEqual(session.entry(id: bank)?.attachments.map(\.name), ["note.txt"])

        let file = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString).txt")
        try Data("hello".utf8).write(to: file)
        addTeardownBlock { try? FileManager.default.removeItem(at: file) }
        try session.addAttachments(entryId: bank, files: [file])
        XCTAssertTrue(session.isDirty)
        XCTAssertEqual(session.entry(id: bank)?.attachments.count, 2)
        XCTAssertEqual(try session.attachmentData(entryId: bank, name: file.lastPathComponent), Data("hello".utf8))

        // an unreadable file attaches nothing
        let missing = file.deletingLastPathComponent().appendingPathComponent("missing-\(UUID().uuidString)")
        XCTAssertThrowsError(try session.addAttachments(entryId: bank, files: [file, missing]))
        XCTAssertEqual(session.entry(id: bank)?.attachments.count, 2)

        // Quick Look gets an owner-only copy, deleted on lock
        try session.preview(entryId: bank, name: "note.txt")
        let preview = try XCTUnwrap(session.previewURL)
        XCTAssertTrue(preview.path.hasPrefix(VaultSession.previewDirectory.path))
        XCTAssertEqual(preview.lastPathComponent, "note.txt")
        let perms = try FileManager.default.attributesOfItem(atPath: preview.path)[.posixPermissions] as? Int
        XCTAssertEqual(perms, 0o600)

        try session.removeAttachment(entryId: bank, name: "note.txt")
        XCTAssertEqual(session.entry(id: bank)?.attachments.map(\.name), [file.lastPathComponent])

        session.lock()
        XCTAssertNil(session.previewURL)
        XCTAssertFalse(FileManager.default.fileExists(atPath: preview.path))
    }

    func testHistoryAndRestore() async throws {
        let session = await unlocked(try tempCopy())
        let bank = try XCTUnwrap(session.search("bank login").first).id
        XCTAssertEqual(session.history(entryId: bank).map(\.entry.password), ["old-pass-1", "old-pass-2"])

        try session.restoreVersion(entryId: bank, index: 0)
        XCTAssertTrue(session.isDirty)
        XCTAssertEqual(session.entry(id: bank)?.password, "old-pass-1")
        XCTAssertEqual(session.history(entryId: bank).last?.entry.password, "bank-pass-3")

        XCTAssertThrowsError(try session.restoreVersion(entryId: bank, index: 99))
        XCTAssertEqual(session.history(entryId: "nope"), [])
    }

    func testImportCSVSelectsTheNewGroup() async throws {
        let session = await unlocked(try tempCopy())
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString).csv")
        // Windows Latin-1, as older spreadsheet exports write it: "Café" with é = 0xE9
        try Data("name,url,username,password\nCaf\u{E9},https://cafe.example,u,p\n".unicodeScalars.map { UInt8($0.value) })
            .write(to: file)
        addTeardownBlock { try? FileManager.default.removeItem(at: file) }

        let table = try VaultSession.readImport(at: file)
        XCTAssertEqual(table.mapping, [.title, .url, .username, .password])
        let result = try session.importCSV(table, groupName: "Chrome")
        XCTAssertEqual(result.entries, 1)
        XCTAssertEqual(session.selectedGroupId, result.groupId)
        XCTAssertEqual(session.visibleEntries.map(\.title), ["Café"])
        XCTAssertTrue(session.isDirty)
    }

    func testAttachmentFileNamesStayInTheirFolder() {
        XCTAssertEqual(VaultSession.fileName(for: "../../etc/passwd"), "passwd")
        XCTAssertEqual(VaultSession.fileName(for: ".."), "Attachment")
        XCTAssertEqual(VaultSession.fileName(for: "dir/"), "dir")
        XCTAssertEqual(VaultSession.fileName(for: ""), "Attachment")
        XCTAssertEqual(VaultSession.fileName(for: "scan 1.pdf"), "scan 1.pdf")
    }

    func testLockWithUnsavedChangesNeedsConfirmation() async throws {
        let session = await unlocked(try tempCopy())
        let root = try XCTUnwrap(session.root)
        _ = try session.createGroup(parentId: root.id, name: "Scratch")
        XCTAssertFalse(session.requestLock())
        XCTAssertTrue(session.pendingUnsavedPrompt)
        XCTAssertEqual(session.state, .unlocked)

        // Cancel keeps the edits; Discard locks and drops them
        await session.resolveUnsavedPrompt(save: nil)
        XCTAssertEqual(session.state, .unlocked)
        XCTAssertTrue(session.isDirty)
        XCTAssertFalse(session.requestLock())
        await session.resolveUnsavedPrompt(save: false)
        XCTAssertEqual(session.state, .locked)
        XCTAssertFalse(session.isDirty)
    }

    func testRequestLockWhenCleanLocksImmediately() async throws {
        let session = await unlocked(try tempCopy())
        XCTAssertTrue(session.requestLock())
        XCTAssertEqual(session.state, .locked)
        XCTAssertFalse(session.pendingUnsavedPrompt)
    }

    func testSaveAfterExternalChangeShowsMessage() async throws {
        let url = try tempCopy()
        let session = await unlocked(url)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        // another app changes the file
        try damageOnDisk(url)
        let before = try Data(contentsOf: url)

        do {
            try await session.save()
            XCTFail("expected ChangedOnDisk")
        } catch {
            XCTAssertEqual(error as? VaultError, .ChangedOnDisk)
        }
        XCTAssertEqual(session.actionError, "The database was changed by another app, and the changes could not be merged automatically. Your changes were not saved.")
        XCTAssertTrue(session.changedOnDisk)
        XCTAssertTrue(session.isDirty)
        XCTAssertEqual(try Data(contentsOf: url), before, "nothing may be written")
    }

    func testKdbx3NeedsUpgradeBeforeSave() async throws {
        let url = try tempCopy(of: "kdbx3.kdbx")
        let session = await unlocked(url)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        let original = try Data(contentsOf: url)

        // Save asks for confirmation first; Cancel writes nothing
        await session.saveRequested()
        XCTAssertTrue(session.pendingUpgradePrompt)
        await session.resolveUpgradePrompt(upgrade: false)
        XCTAssertEqual(try Data(contentsOf: url), original)
        XCTAssertTrue(session.isDirty)

        await session.saveRequested()
        await session.resolveUpgradePrompt(upgrade: true)
        XCTAssertNil(session.actionError)
        XCTAssertFalse(session.isDirty)
        XCTAssertNotEqual(try Data(contentsOf: url), original)
        let reopened = await unlocked(url)
        XCTAssertTrue(reopened.root?.children.contains { $0.name == "Mine" } == true)
    }

    // MARK: Auto-save, saving while editing, auto-lock

    private func waitUntil(_ condition: () -> Bool, file: StaticString = #filePath, line: UInt = #line) async {
        let deadline = Date.now.addingTimeInterval(10)
        while !condition() && Date.now < deadline { try? await Task.sleep(for: .milliseconds(20)) }
        XCTAssertTrue(condition(), "timed out", file: file, line: line)
    }

    private func groupNames(_ url: URL) async -> [String] {
        let s = await unlocked(url)
        return s.root?.children.map(\.name) ?? []
    }

    func testEditDuringSaveIsAllowedAndNotLost() async throws {
        let url = try tempCopy()
        let session = await unlocked(url)
        let root = try XCTUnwrap(session.root).id
        _ = try session.createGroup(parentId: root, name: "First")
        let saving = Task { try await session.save() }
        while !session.isSaving { await Task.yield() }
        _ = try session.createGroup(parentId: root, name: "During") // no "being saved" refusal
        _ = try await saving.value
        XCTAssertNotNil(session.lastSaved)
        // the snapshot may or may not include "During" (timing); either way it is not lost:
        // the session stays dirty until a save wrote it (deterministic version: core/tests/create.rs)
        if session.isDirty { try await session.save() }
        XCTAssertFalse(session.isDirty)
        let names = await groupNames(url)
        XCTAssertTrue(names.contains("First") && names.contains("During"), "\(names)")
    }

    func testAutoSaveWritesEveryEdit() async throws {
        let url = try tempCopy()
        let session = await unlocked(url, autoSave: true)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Auto")
        await waitUntil { !session.isDirty && !session.isSaving && session.lastSaved != nil }
        let names = await groupNames(url)
        XCTAssertTrue(names.contains("Auto"))
    }

    func testAutoSaveSkipsKdbx3() async throws {
        let session = await unlocked(try tempCopy(of: "kdbx3.kdbx"), autoSave: true)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertTrue(session.isDirty)
        XCTAssertFalse(session.isSaving)
        XCTAssertFalse(session.pendingUpgradePrompt)
    }

    func testLockRequestedDuringSaveLocksWhenSaveEnds() async throws {
        let session = await unlocked(try tempCopy())
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        let saving = Task { await session.saveRequested() }
        while !session.isSaving { await Task.yield() }
        XCTAssertFalse(session.requestLock())
        XCTAssertFalse(session.pendingUnsavedPrompt)
        await saving.value
        XCTAssertEqual(session.state, .locked)
    }

    func testRequestLockWithAutoSaveSavesThenLocks() async throws {
        let url = try tempCopy()
        let defaults = testDefaults(autoSave: false)
        let session = VaultSession(defaults: defaults)
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Before Lock")
        defaults.set(true, forKey: Preferences.autoSave) // turned on with unsaved edits
        XCTAssertFalse(session.requestLock())
        XCTAssertFalse(session.pendingUnsavedPrompt)
        await waitUntil { session.state == .locked }
        let names = await groupNames(url)
        XCTAssertTrue(names.contains("Before Lock"))
    }

    func testAutoLockClosesEditorAndPromptsWithoutAutoSave() async throws {
        let session = await unlocked(try tempCopy())
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        session.beginNewEntry()
        XCTAssertNotNil(session.editor)
        session.autoLock()
        XCTAssertNil(session.editor)
        XCTAssertTrue(session.pendingUnsavedPrompt)
        XCTAssertEqual(session.state, .unlocked)
    }

    func testAutoLockWithoutEditsLocks() async throws {
        let session = await unlocked(try tempCopy())
        session.beginNewEntry()
        session.autoLock()
        XCTAssertEqual(session.state, .locked)
    }

    func testLockDuringSaveLeavesSessionLocked() async throws {
        let session = await unlocked(try tempCopy())
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        let saving = Task { _ = try? await session.save() }
        while !session.isSaving { await Task.yield() }
        session.lock()
        await saving.value
        XCTAssertEqual(session.state, .locked)
        XCTAssertNil(session.root)
        XCTAssertFalse(session.isSaving)
        XCTAssertNil(session.actionError)
    }

    func testLockClearsClipboardWhenUnchanged() async throws {
        let pb = NSPasteboard(name: .init(UUID().uuidString))
        let session = VaultSession(clipboard: Clipboard(pasteboard: pb), defaults: testDefaults())
        await session.unlock(fileURL: fixture, password: "weakbox-test", keyfileURL: nil)
        session.clipboard.copy("secret", clearAfter: .seconds(3600))
        XCTAssertEqual(pb.string(forType: .string), "secret")
        session.lock()
        XCTAssertNil(pb.string(forType: .string))
    }

    func testLockKeepsClipboardChangedByUser() async {
        let pb = NSPasteboard(name: .init(UUID().uuidString))
        let session = VaultSession(clipboard: Clipboard(pasteboard: pb), defaults: testDefaults())
        await session.unlock(fileURL: fixture, password: "weakbox-test", keyfileURL: nil)
        session.clipboard.copy("secret", clearAfter: .seconds(3600))
        pb.clearContents()
        pb.setString("user copied", forType: .string)
        session.lock()
        XCTAssertEqual(pb.string(forType: .string), "user copied")
    }

    func testFriendlyMessageForMissingFile() async {
        let session = VaultSession(defaults: testDefaults())
        let missing = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID().uuidString).kdbx")
        await session.unlock(fileURL: missing, password: "x", keyfileURL: nil)
        XCTAssertTrue(session.errorMessage?.hasPrefix("Could not read or write the file: ") == true, session.errorMessage ?? "nil")
        XCTAssertFalse(session.errorMessage?.contains("VaultError") == true)
    }

    // MARK: Fix round 1

    func testOpenEditorBlocksLockOpenAndQuit() async throws {
        let session = await unlocked(try tempCopy())
        session.beginNewEntry()
        let request = try XCTUnwrap(session.editor)

        XCTAssertFalse(session.requestLock())
        XCTAssertEqual(session.state, .unlocked)
        XCTAssertNotNil(session.editor)
        XCTAssertFalse(session.pendingUnsavedPrompt)

        session.requestOpen()
        XCTAssertEqual(session.state, .unlocked)
        XCTAssertFalse(session.openRequested)

        // Cmd+N / Cmd+E do not replace the open editor (and its typed text)
        session.beginNewEntry()
        session.selectedEntryId = session.root?.children.first?.entries.first?.id
        session.beginEditSelected()
        XCTAssertEqual(session.editor?.id, request.id)

        // quit is cancelled, the editor stays visible
        let delegate = AppDelegate()
        delegate.session = session
        XCTAssertEqual(delegate.applicationShouldTerminate(NSApplication.shared), .terminateCancel)
        XCTAssertNotNil(session.editor)

        // once the editor is closed, a clean session locks as before
        session.editor = nil
        XCTAssertTrue(session.requestLock())
        XCTAssertEqual(session.state, .locked)
    }

    func testChangedOnDiskAlertSaysReopenDiscards() async throws {
        let url = try tempCopy()
        let session = await unlocked(url)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        try damageOnDisk(url)
        _ = try? await session.save()
        XCTAssertEqual(session.actionAlertMessage,
                       "The database was changed by another app, and the changes could not be merged automatically. Your changes were not saved. Reopening discards your unsaved changes.")
        // other errors do not get the sentence
        session.report(VaultError.NotFound(id: "x"))
        XCTAssertEqual(session.actionAlertMessage, "The item no longer exists.")
    }

    func testSaveCopyKeepsUnsavedEditsAfterChangedOnDisk() async throws {
        let url = try tempCopy()
        let session = await unlocked(url)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        try damageOnDisk(url)
        _ = try? await session.save()
        XCTAssertTrue(session.saveFailed)
        XCTAssertTrue(session.changedOnDisk)
        let damaged = try Data(contentsOf: url)

        let copy = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID()).kdbx")
        defer { try? FileManager.default.removeItem(at: copy) }
        session.actionError = nil  // the alert was dismissed
        await session.saveCopy(to: copy)

        XCTAssertNil(session.actionError)
        XCTAssertTrue(session.isDirty, "a copy does not count as saved")
        XCTAssertEqual(session.fileURL, url)
        XCTAssertEqual(try Data(contentsOf: url), damaged, "the original is not touched")
        let attributes = try FileManager.default.attributesOfItem(atPath: copy.path)
        XCTAssertEqual(attributes[.posixPermissions] as? Int, 0o600)
        // the copy opens with the same password and has the edit
        let reopened = try Vault.openBytes(data: Data(contentsOf: copy), password: "weakbox-test", keyfile: nil)
        XCTAssertTrue(reopened.root().children.contains { $0.name == "Mine" })
    }

    func testSaveCopyRefusesTheDatabaseItself() async throws {
        let url = try tempCopy()
        let session = await unlocked(url)
        let before = try Data(contentsOf: url)
        await session.saveCopy(to: url)
        XCTAssertEqual(session.actionError, "Choose a different file. Save writes the open database itself.")
        XCTAssertEqual(try Data(contentsOf: url), before)
    }

    func testSaveFailedClearsWithTheNextReport() async throws {
        let url = try tempCopy()
        let session = await unlocked(url)
        try damageOnDisk(url)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        _ = try? await session.save()
        XCTAssertTrue(session.saveFailed)
        session.report(VaultError.NotFound(id: "x"))
        XCTAssertFalse(session.saveFailed)
    }

    func testSaveFromUnsavedPromptOnKdbx3PresentsUpgradePromptAndWritesNothing() async throws {
        let url = try tempCopy(of: "kdbx3.kdbx")
        let session = await unlocked(url)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        let original = try Data(contentsOf: url)

        XCTAssertFalse(session.requestLock())
        XCTAssertTrue(session.pendingUnsavedPrompt)
        await session.resolveUnsavedPrompt(save: true)
        XCTAssertFalse(session.pendingUnsavedPrompt)
        XCTAssertTrue(session.pendingUpgradePrompt)
        XCTAssertEqual(session.state, .unlocked)
        XCTAssertEqual(try Data(contentsOf: url), original)

        // The alert was lost on screen: a repeated Save must change the flag again (false -> true)
        nonisolated(unsafe) var changed = false
        withObservationTracking { _ = session.pendingUpgradePrompt } onChange: { changed = true }
        await session.saveRequested()
        XCTAssertTrue(changed)
        XCTAssertTrue(session.pendingUpgradePrompt)

        // Upgrade continues the original action: save, then lock
        await session.resolveUpgradePrompt(upgrade: true)
        XCTAssertEqual(session.state, .locked)
        XCTAssertNotEqual(try Data(contentsOf: url), original)
        let reopened = await unlocked(url)
        XCTAssertTrue(reopened.root?.children.contains { $0.name == "Mine" } == true)
    }

    // MARK: Upgrade-prompt continuation

    /// Dirty KDBX 3 session sitting at the upgrade prompt that the Save button of the unsaved
    /// prompt opened (continuation: lock).
    private func atUpgradePromptFromUnsavedPrompt(_ url: URL) async throws -> VaultSession {
        let session = await unlocked(url)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        XCTAssertFalse(session.requestLock())
        await session.resolveUnsavedPrompt(save: true)
        XCTAssertTrue(session.pendingUpgradePrompt)
        return session
    }

    func testCancelledUpgradeDoesNotLeaveStaleContinuation() async throws {
        let url = try tempCopy(of: "kdbx3.kdbx")
        let session = try await atUpgradePromptFromUnsavedPrompt(url)
        // the alert's Cancel button
        await session.resolveUpgradePrompt(upgrade: false)
        XCTAssertFalse(session.pendingUpgradePrompt)
        XCTAssertEqual(session.state, .unlocked)

        // later: plain Cmd+S, confirm the upgrade
        await session.saveRequested()
        await session.resolveUpgradePrompt(upgrade: true)
        XCTAssertEqual(session.state, .unlocked, "a plain save must not lock")
        XCTAssertFalse(session.isDirty)
    }

    func testLockDropsPendingUpgradeContinuation() async throws {
        let url = try tempCopy(of: "kdbx3.kdbx")
        let session = try await atUpgradePromptFromUnsavedPrompt(url)
        session.lock()
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Again")
        await session.saveRequested()
        await session.resolveUpgradePrompt(upgrade: true)
        XCTAssertEqual(session.state, .unlocked)
    }

    func testStaleSaveDoesNotRunContinuation() async throws {
        let session = await unlocked(try tempCopy())
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        let saving = Task { await session.saveRequested(then: .open) }
        while !session.isSaving { await Task.yield() }
        session.lock()
        await saving.value
        XCTAssertEqual(session.state, .locked)
        XCTAssertFalse(session.openRequested, "continuation of a discarded save must not run")
    }

    // MARK: Save branch of the unsaved prompt (KDBX 4)

    func testSaveFromUnsavedPromptWritesThenLocks() async throws {
        let url = try tempCopy()
        let session = await unlocked(url)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Saved By Prompt")
        XCTAssertFalse(session.requestLock())
        await session.resolveUnsavedPrompt(save: true)
        XCTAssertEqual(session.state, .locked)
        let reopened = await unlocked(url)
        XCTAssertTrue(reopened.root?.children.contains { $0.name == "Saved By Prompt" } == true)
    }

    func testSaveFromUnsavedPromptFailureStaysUnlockedAndDirty() async throws {
        let url = try tempCopy()
        let session = await unlocked(url)
        _ = try session.createGroup(parentId: try XCTUnwrap(session.root).id, name: "Mine")
        try damageOnDisk(url)

        XCTAssertFalse(session.requestLock())
        await session.resolveUnsavedPrompt(save: true)
        XCTAssertEqual(session.state, .unlocked)
        XCTAssertTrue(session.isDirty)
        XCTAssertTrue(session.changedOnDisk)
        XCTAssertNotNil(session.actionError)
    }

    // MARK: Icons

    private func samplePNG() throws -> Data {
        let image = NSImage(size: NSSize(width: 200, height: 100), flipped: false) { rect in
            NSColor.red.setFill()
            rect.fill()
            return true
        }
        return try XCTUnwrap(IconImage.png128(from: image))
    }

    func testIconSymbolsCoverAll69BuiltInIcons() {
        XCTAssertEqual(EntryIconView.symbols.count, 69)
        for name in EntryIconView.symbols {
            XCTAssertNotNil(NSImage(systemSymbolName: name, accessibilityDescription: nil), name)
        }
    }

    func testPng128IsSquareWithTransparentPadding() throws {
        let rep = try XCTUnwrap(NSBitmapImageRep(data: try samplePNG()))
        XCTAssertEqual(rep.pixelsWide, 128)
        XCTAssertEqual(rep.pixelsHigh, 128)
        // 2:1 image: opaque in the middle, transparent bands above and below
        XCTAssertEqual(try XCTUnwrap(rep.colorAt(x: 32, y: 32)).alphaComponent, 1, accuracy: 0.01)
        XCTAssertEqual(try XCTUnwrap(rep.colorAt(x: 32, y: 2)).alphaComponent, 0, accuracy: 0.01)
    }

    func testSetEntryIconShowsInEntry() async throws {
        let session = await unlocked(try tempCopy())
        let hit = try XCTUnwrap(session.root?.children.first?.entries.first)
        try session.setEntryIcon(entryId: hit.id, icon: .builtin(index: 19))
        XCTAssertEqual(session.entry(id: hit.id)?.icon, .builtin(index: 19))
    }

    func testSetEntryIconImageCachesAndLockClears() async throws {
        let session = await unlocked(try tempCopy())
        let hit = try XCTUnwrap(session.root?.children.first?.entries.first)
        let id = try session.setEntryIconImage(entryId: hit.id, png: try samplePNG())
        XCTAssertEqual(session.entry(id: hit.id)?.icon, .custom(id: id))
        XCTAssertNotNil(session.iconImage(id: id))
        XCTAssertFalse(session.iconCache.isEmpty)
        session.lock()
        XCTAssertTrue(session.iconCache.isEmpty)
    }

    private func sessionWithSite(_ defaults: UserDefaults, favicon: @escaping @Sendable (URL) async throws -> Data)
        async throws -> (VaultSession, String) {
        let session = VaultSession(defaults: defaults, fetchFavicon: favicon)
        await session.unlock(fileURL: try tempCopy(), password: "weakbox-test", keyfileURL: nil)
        let id = try session.saveEntry(groupId: try XCTUnwrap(session.root?.id), draft: EntryDraft(
            id: nil, title: "Site", username: "", password: "", url: " https://example.org/login ", notes: ""))
        return (session, id)
    }

    func testSavedEntryWithDefaultIconGetsFavicon() async throws {
        let png = try samplePNG()
        let (session, id) = try await sessionWithSite(testDefaults()) { url in
            XCTAssertEqual(url.host(), "example.org")
            return png
        }
        session.downloadIconIfDefault(entryId: id)
        await session.iconDownload?.value
        guard case .custom(let iconId) = session.entry(id: id)?.icon else { return XCTFail("no favicon set") }
        XCTAssertNotNil(session.iconImage(id: iconId))
    }

    func testNoFaviconWhenOffOrIconChosen() async throws {
        let defaults = testDefaults()
        defaults.set(false, forKey: Preferences.downloadIcons)
        let (session, id) = try await sessionWithSite(defaults) { _ in
            XCTFail("website contacted")
            throw URLError(.cancelled)
        }
        session.downloadIconIfDefault(entryId: id)
        XCTAssertNil(session.iconDownload)

        defaults.set(true, forKey: Preferences.downloadIcons)
        try session.setEntryIcon(entryId: id, icon: .builtin(index: 19))
        session.downloadIconIfDefault(entryId: id)
        XCTAssertNil(session.iconDownload)
    }

    func testFaviconDroppedWhenIconChangedMeanwhile() async throws {
        let png = try samplePNG()
        let (session, id) = try await sessionWithSite(testDefaults()) { _ in png }
        session.downloadIconIfDefault(entryId: id)
        try session.setEntryIcon(entryId: id, icon: .builtin(index: 19)) // before the download finishes
        await session.iconDownload?.value
        XCTAssertEqual(session.entry(id: id)?.icon, .builtin(index: 19))
    }

    // MARK: Website icons for many entries

    /// Hosts the favicon stub was asked for.
    private actor FetchLog {
        var hosts: [String] = []
        func add(_ url: URL) { hosts.append(url.host() ?? "") }
    }

    private func iconSession(defaults: UserDefaults? = nil, favicon: @escaping @Sendable (URL) async throws -> Data)
        async throws -> VaultSession {
        let session = VaultSession(defaults: defaults ?? testDefaults(), fetchFavicon: favicon)
        await session.unlock(fileURL: try tempCopy(), password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.state, .unlocked)
        return session
    }

    /// A new group below the root with an entry per URL; returns the group and entry ids.
    private func sites(_ session: VaultSession, _ name: String, _ urls: [String]) throws -> (String, [String]) {
        let group = try session.createGroup(parentId: try XCTUnwrap(session.root?.id), name: name)
        let ids = try urls.map { url in
            try session.saveEntry(groupId: group, draft: EntryDraft(
                id: nil, title: url, username: "", password: "", url: url, notes: ""))
        }
        return (group, ids)
    }

    /// The Visa entry of the fixture: default icon, https://card.example/, alone in "Cards".
    private func cardsGroup(_ session: VaultSession) throws -> (group: String, entry: String) {
        let cards = try XCTUnwrap(session.root?.children.first { $0.name == "Banking" }?.children.first)
        return (cards.id, try XCTUnwrap(cards.entries.first).id)
    }

    func testBulkIconDownloadFetchesEachHostOnce() async throws {
        let png = try samplePNG()
        let log = FetchLog()
        let session = try await iconSession { url in
            await log.add(url)
            return png
        }
        let (group, ids) = try sites(session, "Sites", ["https://github.com/login", "http://github.com", "https://example.org"])
        try session.setEntryIcon(entryId: ids[2], icon: .builtin(index: 19))

        let all = session.iconCandidates(.database)
        XCTAssertEqual(all["github.com"]?.count, 2)
        XCTAssertNil(all["example.org"])
        XCTAssertNotNil(all["card.example"]) // the fixture's own entries count for the whole database

        session.downloadIcons(.group(group))
        XCTAssertEqual(session.iconProgress, IconProgress(done: 0, total: 1))
        await session.bulkIconDownload?.value

        let fetched = await log.hosts
        XCTAssertEqual(fetched, ["github.com"])
        guard case .custom(let first) = session.entry(id: ids[0])?.icon else { return XCTFail("no icon set") }
        XCTAssertEqual(session.entry(id: ids[1])?.icon, .custom(id: first))
        XCTAssertEqual(session.entry(id: ids[2])?.icon, .builtin(index: 19))
        XCTAssertEqual(session.iconSummary, "2 icons downloaded.")
        XCTAssertTrue(session.isDirty)
        XCTAssertNil(session.iconProgress)
    }

    func testBulkIconDownloadIgnoresTheAutoDownloadSetting() async throws {
        let png = try samplePNG()
        let defaults = testDefaults()
        defaults.set(false, forKey: Preferences.downloadIcons)
        let log = FetchLog()
        let session = try await iconSession(defaults: defaults) { url in
            await log.add(url)
            return png
        }
        session.downloadIcons(.database)
        await session.bulkIconDownload?.value
        let fetched = await log.hosts
        XCTAssertTrue(fetched.contains("card.example"))
        XCTAssertNotNil(session.iconSummary)
    }

    func testBulkIconDownloadReportsSitesWithoutIcon() async throws {
        let png = try samplePNG()
        let session = try await iconSession { url in
            if url.host() == "nothing.example" { throw Favicon.NotFound(host: "nothing.example") }
            return png
        }
        let (group, _) = try sites(session, "Sites", ["https://github.com", "https://nothing.example/x"])
        session.downloadIcons(.group(group))
        await session.bulkIconDownload?.value
        XCTAssertEqual(session.iconSummary, "1 icon downloaded, 1 site had none.")
    }

    func testBulkIconDownloadSkipsEntriesChangedMeanwhile() async throws {
        let png = try samplePNG()
        let (gate, open) = AsyncStream<Void>.makeStream()
        let session = try await iconSession { _ in
            for await _ in gate {}
            return png
        }
        let cards = try cardsGroup(session)
        session.downloadIcons(.group(cards.group))
        try session.setEntryIcon(entryId: cards.entry, icon: .builtin(index: 19)) // before the download finishes
        open.finish()
        await session.bulkIconDownload?.value
        XCTAssertEqual(session.entry(id: cards.entry)?.icon, .builtin(index: 19))
        XCTAssertEqual(session.iconSummary, "0 icons downloaded.")
    }

    func testBulkIconDownloadStopsOnLock() async throws {
        let png = try samplePNG()
        let (gate, open) = AsyncStream<Void>.makeStream()
        let session = try await iconSession { _ in
            for await _ in gate {}
            return png
        }
        let cards = try cardsGroup(session)
        session.downloadIcons(.group(cards.group))
        XCTAssertNotNil(session.iconProgress)
        session.lock()
        open.finish()
        await session.bulkIconDownload?.value
        XCTAssertNil(session.iconProgress)
        XCTAssertNil(session.iconSummary)

        await session.unlock(fileURL: try XCTUnwrap(session.fileURL), password: "weakbox-test", keyfileURL: nil)
        XCTAssertEqual(session.entry(id: cards.entry)?.icon, .builtin(index: 0))
        XCTAssertFalse(session.isDirty)
    }

    func testBulkIconDownloadFetchesAtMostFourAtATime() async throws {
        actor InFlight {
            var now = 0, most = 0, total = 0
            func start() { now += 1; total += 1; most = max(most, now) }
            func end() { now -= 1 }
        }
        let png = try samplePNG()
        let flight = InFlight()
        let session = try await iconSession { _ in
            await flight.start()
            try? await Task.sleep(for: .milliseconds(50))
            await flight.end()
            return png
        }
        let (group, _) = try sites(session, "Sites", (1...7).map { "https://site\($0).example" })
        session.downloadIcons(.group(group))
        await session.bulkIconDownload?.value
        let (most, total) = await (flight.most, flight.total)
        XCTAssertEqual(total, 7)
        XCTAssertLessThanOrEqual(most, 4)
        XCTAssertGreaterThan(most, 1)
        XCTAssertEqual(session.iconSummary, "7 icons downloaded.")
    }

    func testGroupScopeOnlyCoversThatGroup() async throws {
        let session = try await iconSession { _ in throw URLError(.cancelled) }
        let (a, aIds) = try sites(session, "A", ["https://a.example"])
        _ = try sites(session, "B", ["https://b.example"])
        XCTAssertEqual(session.iconCandidates(.group(a)), ["a.example": aIds])
        XCTAssertNotNil(session.iconCandidates(.database)["b.example"])
    }

    func testImportOffersIconsOnlyWithWebsites() async throws {
        let session = try await iconSession { _ in throw URLError(.cancelled) }
        let noURLs = CsvTable(headers: ["name", "password"], rows: [["Wifi", "p"]], mapping: [.title, .password], warnings: [])
        _ = try session.importCSV(noURLs, groupName: "Plain")
        XCTAssertNil(session.iconOffer)

        let withURLs = CsvTable(headers: ["name", "url"], rows: [["Site", "https://site.example"]], mapping: [.title, .url], warnings: [])
        let result = try session.importCSV(withURLs, groupName: "Chrome")
        XCTAssertEqual(session.iconOffer, .group(result.groupId))
    }
}
