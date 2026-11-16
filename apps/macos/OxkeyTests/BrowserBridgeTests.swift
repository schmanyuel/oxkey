import CryptoKit
import Security
import XCTest
import OxkeyKit
@testable import Oxkey

@MainActor
final class BrowserBridgeTests: XCTestCase {
    private let service = "dev.oxkey.browser-pairing.tests.\(UUID())"
    private var session: VaultSession!
    private var bridge: BrowserBridge!
    private var connection: BrowserBridge.Connection!
    private var defaults: UserDefaults!
    /// Answer of the pairing prompt, and the browser names it was shown with.
    private var approve = true
    private var prompted: [String] = []
    /// Answer of the Touch ID prompt for a passkey sign-in.
    private var owner = true
    private var nextId = 0
    private var opened: [String] = []
    private var searched: [String] = []

    override func setUp() async throws {
        session = await unlocked(try tempCopy())
        defaults = testDefaults()
        bridge = BrowserBridge(
            session: session, pairing: BrowserPairing(service: service),
            confirmPairing: { browser, _ in
                self.prompted.append(browser)
                return self.approve
            },
            openMainWindow: {}, openGenerator: {},
            openEntry: { self.opened.append($0) },
            openSearch: { self.searched.append($0) },
            confirmOwner: { _ in self.owner }, defaults: defaults)
        connection = BrowserBridge.Connection()
    }

    override func tearDown() {
        SecItemDelete([
            kSecClass as String: kSecClassGenericPassword,
            kSecUseDataProtectionKeychain as String: true,
            kSecAttrService as String: service,
        ] as CFDictionary)
    }

    // MARK: Helpers

    /// Sends one request; returns the whole response and checks it answers this request.
    private func send(_ type: String, _ fields: [String: Any] = [:]) async throws -> [String: Any] {
        nextId += 1
        var request = fields
        request["id"] = nextId
        request["type"] = type
        let data = await bridge.handle(try JSONSerialization.data(withJSONObject: request), on: connection)
        let response = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
        XCTAssertEqual(response["id"] as? Int, nextId)
        return response
    }

    private func result(_ type: String, _ fields: [String: Any] = [:]) async throws -> [String: Any] {
        let response = try await send(type, fields)
        XCTAssertEqual(response["ok"] as? Bool, true, "\(type): \(response)")
        return try XCTUnwrap(response["result"] as? [String: Any], "\(type): \(response)")
    }

    /// Sends a request that must fail with `code`.
    private func expect(_ code: String, _ type: String, _ fields: [String: Any] = [:],
                        line: UInt = #line) async throws {
        let response = try await send(type, fields)
        XCTAssertEqual(response["ok"] as? Bool, false, "\(type): \(response)", line: line)
        XCTAssertNil(response["result"], line: line)
        XCTAssertEqual(response["error"] as? String, code, type, line: line)
    }

    private func mac(_ secret: Data, _ nonce: Data) -> String {
        Data(HMAC<SHA256>.authenticationCode(for: nonce, using: SymmetricKey(data: secret))).base64EncodedString()
    }

    private func base64(_ value: Any?) throws -> Data {
        try XCTUnwrap(Data(base64Encoded: XCTUnwrap(value as? String)))
    }

    @discardableResult
    private func authenticate() async throws -> [String: Any] {
        let paired = try await result("pair", ["code": "123456"])
        let nonce = try base64(try await result("hello")["nonce"])
        return try await result("auth", [
            "pairing_id": try XCTUnwrap(paired["pairing_id"] as? String),
            "mac": mac(try base64(paired["secret"]), nonce),
        ])
    }

    private func addEntry(_ title: String, url: String, totp: Bool = false) throws -> String {
        let fields = totp ? [CustomField(key: "otp", value: "otpauth://totp/Ex:me?secret=GEZDGNBVGY3TQOJQ&issuer=Ex", protected: true)] : []
        return try session.saveEntry(groupId: XCTUnwrap(session.root?.id), draft: EntryDraft(
            id: nil, title: title, username: "me", password: "\(title)-secret", url: url, notes: "",
            customFields: fields))
    }

    private func ids(_ result: [String: Any]) throws -> [String] {
        try XCTUnwrap(result["entries"] as? [[String: Any]]).compactMap { $0["id"] as? String }
    }

    private var fixtureEntryId: String {
        get throws {
            try XCTUnwrap(session.search("bank").first?.id)
        }
    }

    // MARK: Tests

    /// A Bitwarden login with a passkey for example.com (synthetic test key).
    private func addPasskey(title: String = "Example", credentialId: String = "00112233-4455-6677-8899-aabbccddeeff") throws -> String {
        let json = #"""
        {"encrypted": false, "items": [{"type": 1, "name": "\#(title)", "login": {"username": "me",
         "uris": [{"uri": "https://example.com"}], "fido2Credentials": [{
         "credentialId": "\#(credentialId)", "keyType": "public-key",
         "keyAlgorithm": "ECDSA", "keyCurve": "P-256",
         "keyValue": "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgzSN9gY-P1aSAnVdBl5gm1X5G3NTQWOXcJS-x8mL-EtyhRANCAAT140js3buZu0cFAXzF_WfLG_jA5-iliq6ytoTpgRU5yuUME46d3i4edGbfi2ZX_djWPAd1_z8_CyynI-VjYF6j",
         "rpId": "example.com", "userHandle": "dXNlcg", "userName": "me@example.com"}]}}]}
        """#
        let result = try session.importCSV(OxkeyKit.readImport(text: json), groupName: "Passkeys")
        let group = try XCTUnwrap(session.root?.children.first { $0.id == result.groupId })
        return try XCTUnwrap(group.entries.first?.id)
    }

    func testPasskeysOffHandsOverToBrowser() async throws {
        _ = try addPasskey()
        try await authenticate()
        defaults.set(false, forKey: Preferences.browserPasskeys)
        let list = try await result("passkey_list", ["url": "https://example.com/", "rp_id": "example.com"])
        XCTAssertEqual((list["passkeys"] as? [Any])?.count, 0)
        try await expect("invalid", "passkey_assert", ["url": "https://example.com/", "rp_id": "example.com", "client_data_hash": "AAAA"])
        try await expect("invalid", "passkey_create", ["url": "https://example.com/", "rp_id": "example.com"])
    }

    func testPasskeySignIn() async throws {
        let id = try addPasskey()
        try await authenticate()
        let page = "https://login.example.com/signin"

        let list = try await result("passkey_list", ["url": page, "rp_id": "example.com"])
        let choices = try XCTUnwrap(list["passkeys"] as? [[String: Any]])
        XCTAssertEqual(choices.count, 1)
        XCTAssertEqual(choices[0]["entry_id"] as? String, id)
        XCTAssertEqual(choices[0]["credential_id"] as? String, "ABEiM0RVZneImaq7zN3u_w")
        XCTAssertNil(choices[0]["private_key"])

        let hash = Data(repeating: 7, count: 32).base64EncodedString()
        let request: [String: Any] = ["url": page, "rp_id": "example.com", "entry_id": id, "client_data_hash": hash]
        let signed = try await result("passkey_assert", request)
        XCTAssertEqual(signed["credential_id"] as? String, "ABEiM0RVZneImaq7zN3u_w")
        XCTAssertEqual(signed["user_handle"] as? String, "dXNlcg")
        XCTAssertEqual(try base64(signed["authenticator_data"]).count, 37)
        XCTAssertFalse(try base64(signed["signature"]).isEmpty)

        // a site the passkey does not fit, a cancelled Touch ID prompt, a locked database
        try await expect("invalid", "passkey_assert", request.merging(["url": "https://evil.com"]) { $1 })
        try await expect("invalid", "passkey_list", ["url": "https://evil.com", "rp_id": "example.com"])
        owner = false
        try await expect("denied", "passkey_assert", request)
        owner = true
        session.lock()
        try await expect("locked", "passkey_assert", request)
    }

    func testSeveralPasskeysNeedTheEntryTheUserPicked() async throws {
        let work = try addPasskey(title: "Work")
        let personal = try addPasskey(title: "Personal", credentialId: "11112233-4455-6677-8899-aabbccddeeff")
        try await authenticate()
        let hash = Data(repeating: 7, count: 32).base64EncodedString()
        let request: [String: Any] = ["url": "https://example.com/", "rp_id": "example.com", "client_data_hash": hash]

        // the extension lists both, the user picks in the extension and names the entry
        let list = try await result("passkey_list", ["url": "https://example.com/", "rp_id": "example.com"])
        let ids = try XCTUnwrap(list["passkeys"] as? [[String: Any]]).compactMap { $0["entry_id"] as? String }
        XCTAssertEqual(Set(ids), [work, personal])
        let signed = try await result("passkey_assert", request.merging(["entry_id": personal]) { $1 })
        XCTAssertEqual(signed["credential_id"] as? String, "EREiM0RVZneImaq7zN3u_w")

        // no entry named is ambiguous, an entry that is not a candidate is not found
        try await expect("invalid", "passkey_assert", request)
        try await expect("not_found", "passkey_assert", request.merging(["entry_id": "0"]) { $1 })

        // allow_ids narrows to one passkey: no entry needed
        let narrowed = try await result("passkey_assert", request.merging(["allow_ids": ["EREiM0RVZneImaq7zN3u_w"]]) { $1 })
        XCTAssertEqual(narrowed["credential_id"] as? String, "EREiM0RVZneImaq7zN3u_w")
    }

    func testPasskeyCreate() async throws {
        try await authenticate()
        let page = "https://login.example.org/register"
        let request: [String: Any] = [
            "url": page, "rp_id": "example.org", "rp_name": "Example Org",
            "user_name": "me@example.org", "user_handle": "dXNlcg",
        ]
        let made = try await result("passkey_create", request)
        XCTAssertEqual(try base64(made["authenticator_data"]).count, 148)
        XCTAssertFalse(try base64(made["public_key"]).isEmpty)
        XCTAssertFalse(try base64(made["attestation_object"]).isEmpty)
        let id = try XCTUnwrap(made["entry_id"] as? String)
        let entry = try XCTUnwrap(session.entry(id: id))
        XCTAssertEqual(entry.title, "Example Org")
        XCTAssertEqual(entry.passkey?.credentialId, made["credential_id"] as? String)
        XCTAssertEqual(session.entriesForURL("https://example.org").map(\.id), [id])

        // a site the relying party does not fit, a cancelled prompt, a locked database
        try await expect("invalid", "passkey_create", request.merging(["url": "https://evil.com"]) { $1 })
        owner = false
        try await expect("denied", "passkey_create", request)
        owner = true
        session.lock()
        try await expect("locked", "passkey_create", request)
    }

    func testRequestsNeedAuth() async throws {
        try await expect("unpaired", "entries_for_url", ["url": "https://example.com"])
        try await expect("unpaired", "status")
        try await expect("unpaired", "generate", ["kind": "password"])
    }

    func testMalformedRequestIsInvalid() async throws {
        // unreadable JSON: id 0, nothing else to go on
        let data = await bridge.handle(Data("{nope".utf8), on: connection)
        let response = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
        XCTAssertEqual(response["id"] as? Int, 0)
        XCTAssertEqual(response["error"] as? String, "invalid")
        try await authenticate()
        // a required field missing: answered under the request's id
        try await expect("invalid", "credentials", ["url": "https://example.com"])
        try await expect("invalid", "frobnicate")
    }

    func testPairAuthAndReplay() async throws {
        try await expect("invalid", "pair", ["code": "12ab56"])
        let paired = try await result("pair", ["code": "123456"])
        XCTAssertEqual(prompted, ["Browser"]) // no browser name from the host: a fallback, never blank
        let secret = try base64(paired["secret"])
        XCTAssertEqual(secret.count, 32)
        let id = try XCTUnwrap(paired["pairing_id"] as? String)
        // pairing alone does not authenticate the connection
        try await expect("unpaired", "status")

        let nonce = try base64(try await result("hello")["nonce"])
        XCTAssertEqual(nonce.count, 32)
        let auth = ["pairing_id": id, "mac": mac(secret, nonce)]
        let status = try await result("auth", auth)
        XCTAssertEqual(status["state"] as? String, "unlocked")
        XCTAssertEqual(status["database"] as? String, "kdbx4-password.kdbx")
        let state = try await result("status")
        XCTAssertNotNil(state["state"])

        // the nonce is used up: replaying the same auth fails, and a failed auth ends the session
        try await expect("unpaired", "auth", auth)
        try await expect("unpaired", "status")
        // on a new connection without hello there is no nonce either
        connection = BrowserBridge.Connection()
        try await expect("unpaired", "auth", auth)
        // a wrong MAC fails and burns the nonce too
        let next = try base64(try await result("hello")["nonce"])
        try await expect("unpaired", "auth", ["pairing_id": id, "mac": mac(Data(count: 32), next)])
        try await expect("unpaired", "auth", ["pairing_id": id, "mac": mac(secret, next)])

        approve = false
        connection.browser = "Brave Browser"
        try await expect("denied", "pair", ["code": "654321"])
        XCTAssertEqual(prompted.last, "Brave Browser")
    }

    func testEntriesForURLHasNoPasswords() async throws {
        let id = try addEntry("Example", url: "https://example.com", totp: true)
        try await authenticate()
        let listed = try await result("entries_for_url", ["url": "https://example.com/login"])
        let entries = try XCTUnwrap(listed["entries"] as? [[String: Any]])
        XCTAssertEqual(entries.map { $0["id"] as? String }, [id])
        XCTAssertEqual(Set(entries[0].keys), ["id", "title", "username", "url", "has_totp"])
        XCTAssertEqual(entries[0]["has_totp"] as? Bool, true)
        XCTAssertEqual(entries[0]["title"] as? String, "Example")
    }

    func testCredentialsEnforceSite() async throws {
        let id = try addEntry("Example", url: "https://example.com")
        let noURL = try addEntry("Loose", url: "")
        try await authenticate()
        try await expect("site_mismatch", "credentials", ["entry_id": id, "url": "https://other.com"])
        let confirmed = try await result("credentials", ["entry_id": id, "url": "https://other.com", "confirmed": true])
        XCTAssertEqual(confirmed as NSDictionary, ["username": "me", "password": "Example-secret"])
        let onSite = try await result("credentials", ["entry_id": id, "url": "https://example.com/a"])
        XCTAssertEqual(onSite["password"] as? String, "Example-secret")
        try await expect("site_mismatch", "credentials", ["entry_id": noURL, "url": "https://example.com"])
        let loose = try await result("credentials", ["entry_id": noURL, "url": "https://example.com", "confirmed": true])
        XCTAssertEqual(loose["password"] as? String, "Loose-secret")
    }

    func testOpenEntryShowsItInTheApp() async throws {
        let id = try addEntry("Example", url: "https://example.com")
        try await authenticate()
        _ = try await result("open_entry", ["entry_id": id])
        XCTAssertEqual(opened, [id])
        try await expect("not_found", "open_entry", ["entry_id": "00000000-0000-0000-0000-000000000000"])
        XCTAssertEqual(opened, [id])
    }

    func testOpenSearchPassesTheQuery() async throws {
        try await authenticate()
        _ = try await result("open_search", ["query": "example.com"])
        XCTAssertEqual(searched, ["example.com"])
    }

    func testCredentialsForEntryInRecycleBinIsNotFound() async throws {
        let id = try addEntry("Example", url: "https://example.com")
        try await authenticate()
        let listed = try await result("entries_for_url", ["url": "https://example.com"])
        XCTAssertEqual(try ids(listed), [id])
        // deleted in the Mac app while the dropdown shows it
        try session.deleteEntry(id: id)
        let detail = try XCTUnwrap(session.entry(id: id))
        XCTAssertTrue(session.isInRecycleBin(groupId: detail.groupId))
        try await expect("not_found", "credentials", ["entry_id": id, "url": "https://example.com"])
        try await expect("not_found", "credentials", ["entry_id": id, "url": "https://example.com", "confirmed": true])
        try await expect("not_found", "copy", ["entry_id": id, "field": "password"])
        try await expect("not_found", "credentials", ["entry_id": UUID().uuidString, "url": "https://example.com", "confirmed": true])
    }

    func testTotpUsesSameSiteRule() async throws {
        let id = try addEntry("Example", url: "https://example.com", totp: true)
        try await authenticate()
        try await expect("site_mismatch", "totp", ["entry_id": id, "url": "https://other.com"])
        for fields: [String: Any] in [["url": "https://example.com"], ["url": "https://other.com", "confirmed": true]] {
            let totp = try await result("totp", fields.merging(["entry_id": id]) { $1 })
            XCTAssertEqual((totp["code"] as? String)?.count, 6)
            XCTAssertEqual(totp["period"] as? Int, 30)
            XCTAssertTrue((1...30).contains(try XCTUnwrap(totp["remaining"] as? Int)))
        }
    }

    func testTotpWithoutSettingsIsNotFound() async throws {
        let id = try addEntry("Example", url: "https://example.com")
        try await authenticate()
        try await expect("not_found", "totp", ["entry_id": id, "url": "https://example.com"])
        try await expect("not_found", "copy", ["entry_id": id, "field": "totp"])
    }

    func testLockedReturnsLocked() async throws {
        let id = try addEntry("Example", url: "https://example.com")
        try await session.save()
        try await authenticate()
        _ = try await result("credentials", ["entry_id": id, "url": "https://example.com"])
        let recent = try await result("recent")
        XCTAssertEqual(try ids(recent), [id])

        let url = try XCTUnwrap(session.fileURL)
        session.lock()
        for (type, fields) in [
            ("entries_for_url", ["url": "https://example.com"]), ("search", ["query": "a"]), ("recent", [:]),
            ("credentials", ["entry_id": id, "url": "https://example.com"]), ("groups", [:]),
            ("check_login", ["url": "https://example.com", "username": "me", "password": "x"]),
        ] as [(String, [String: Any])] {
            try await expect("locked", type, fields)
        }
        let status = try await result("status")
        XCTAssertEqual(status["state"] as? String, "locked")
        // the generator needs no database
        let generated = try await result("generate", ["kind": "password"])
        XCTAssertNotNil(generated["password"])

        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        let unlocked = try await result("status")
        XCTAssertEqual(unlocked["state"] as? String, "unlocked")
        let recentAfter = try await result("recent")
        XCTAssertEqual(try ids(recentAfter), [])
    }

    func testSearchCapsResults() async throws {
        for i in 1...60 { _ = try addEntry("a\(i)", url: "") }
        try await authenticate()
        nextId += 1
        let request = try JSONSerialization.data(withJSONObject: ["id": nextId, "type": "search", "query": "a"])
        let data = await bridge.handle(request, on: connection)
        XCTAssertLessThan(data.count, NativeFrame.maxLength)
        let response = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
        let entries = try XCTUnwrap((response["result"] as? [String: Any])?["entries"] as? [[String: Any]])
        XCTAssertEqual(entries.count, 50)
        XCTAssertFalse(String(decoding: data, as: UTF8.self).contains("secret"))
    }

    func testSaveLoginFlow() async throws {
        try await authenticate()
        let login: [String: Any] = ["url": "https://new.example.org/signup", "username": "me", "password": "pw1"]
        let first = try await result("check_login", login)
        XCTAssertEqual(first as NSDictionary, ["kind": "new"])
        XCTAssertFalse(session.isDirty)

        let saved = try await result("save_login", login)
        XCTAssertEqual(saved["kind"] as? String, "created")
        let id = try XCTUnwrap(saved["entry_id"] as? String)
        XCTAssertTrue(session.isDirty)
        XCTAssertEqual(session.entry(id: id)?.password, "pw1")

        let again = try await result("check_login", login)
        XCTAssertEqual(again as NSDictionary, ["kind": "unchanged", "entry_id": id])
        let changed = try await result("check_login", login.merging(["password": "pw2"]) { $1 })
        XCTAssertEqual(changed["kind"] as? String, "changed")
        let candidates = try XCTUnwrap(changed["candidates"] as? [[String: Any]])
        XCTAssertEqual(candidates.map { $0["id"] as? String }, [id])
        XCTAssertEqual(Set(candidates[0].keys), ["id", "title", "username", "url", "has_totp"])

        let updated = try await result("save_login", login.merging(["password": "pw2", "entry_id": id]) { $1 })
        XCTAssertEqual(updated as NSDictionary, ["kind": "updated", "entry_id": id])
        XCTAssertEqual(session.entry(id: id)?.password, "pw2")
    }

    func testDiscardOnlyOwnEntries() async throws {
        try await authenticate()
        let login: [String: Any] = ["url": "https://new.example.org", "username": "me", "password": "pw1"]
        let saved = try await result("save_login", login)
        let id = try XCTUnwrap(saved["entry_id"] as? String)
        let discarded = try await result("discard_entry", ["entry_id": id])
        XCTAssertEqual(discarded as NSDictionary, [:])
        XCTAssertTrue(session.isInRecycleBin(groupId: try XCTUnwrap(session.entry(id: id)).groupId))
        // once is enough
        try await expect("denied", "discard_entry", ["entry_id": id])
        // entries the extension did not create
        try await expect("denied", "discard_entry", ["entry_id": try fixtureEntryId])

        // created before a lock: the next unlock forgets it
        let savedOlder = try await result("save_login", login.merging(["username": "you"]) { $1 })
        let older = try XCTUnwrap(savedOlder["entry_id"] as? String)
        try await session.save()
        let url = try XCTUnwrap(session.fileURL)
        session.lock()
        await session.unlock(fileURL: url, password: "weakbox-test", keyfileURL: nil)
        XCTAssertNotNil(session.entry(id: older))
        try await expect("denied", "discard_entry", ["entry_id": older])
        XCTAssertFalse(session.isInRecycleBin(groupId: try XCTUnwrap(session.entry(id: older)).groupId))
    }

    func testGenerateUsesAppSettings() async throws {
        defaults.set(12.0, forKey: "generator.length")
        defaults.set(false, forKey: "generator.symbols")
        // "-" also occurs inside EFF words (t-shirt), so count words with another separator
        defaults.set(4, forKey: "generator.words")
        defaults.set("_", forKey: "generator.separator")
        try await authenticate()
        let generated = try await result("generate", ["kind": "password"])
        let password = try XCTUnwrap(generated["password"] as? String)
        XCTAssertEqual(password.count, 12)
        XCTAssertTrue(password.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber) }, password)
        let generatedPhrase = try await result("generate", ["kind": "passphrase"])
        let passphrase = try XCTUnwrap(generatedPhrase["password"] as? String)
        XCTAssertEqual(passphrase.split(separator: "_").count, 4, passphrase)
        try await expect("invalid", "generate", ["kind": "pin"])
    }

    func testStatusEvent() throws {
        let event = try XCTUnwrap(JSONSerialization.jsonObject(with: bridge.statusEvent) as? NSDictionary)
        XCTAssertEqual(event, ["event": "status", "state": "unlocked", "database": "kdbx4-password.kdbx"])
        // no database chosen yet: null, not left out
        let fresh = BrowserBridge(
            session: VaultSession(defaults: testDefaults()), pairing: BrowserPairing(service: service),
            confirmPairing: { _, _ in false }, openMainWindow: {}, openGenerator: {})
        let locked = try XCTUnwrap(JSONSerialization.jsonObject(with: fresh.statusEvent) as? NSDictionary)
        XCTAssertEqual(locked, ["event": "status", "state": "locked", "database": NSNull()])
    }

    func testRecentListsFilledEntries() async throws {
        let a = try addEntry("A", url: "https://a.example.com")
        let b = try addEntry("B", url: "https://b.example.com")
        try await authenticate()
        _ = try await result("credentials", ["entry_id": a, "url": "https://a.example.com"])
        _ = try await result("credentials", ["entry_id": b, "url": "https://b.example.com"])
        let recent = try await result("recent")
        XCTAssertEqual(try ids(recent), [b, a])
        let copied = try await result("copy", ["entry_id": a, "field": "username"])
        XCTAssertEqual(copied as NSDictionary, [:])
        let recentAfter = try await result("recent")
        XCTAssertEqual(try ids(recentAfter), [a, b])
        let entries = try XCTUnwrap(recentAfter["entries"] as? [[String: Any]])
        XCTAssertTrue(entries.allSatisfy { $0["password"] == nil })
    }

    func testRemovedPairingLogsConnectionOut() async throws {
        try await authenticate()
        let id = try XCTUnwrap(connection.pairingId)
        bridge.removePairing(id: id)
        try await expect("unpaired", "status")
        XCTAssertFalse(BrowserPairing(service: service).list().contains { $0.id == id })
    }

    func testOnlyOnePairingPromptAtATime() async throws {
        var answer: CheckedContinuation<Bool, Never>?
        var prompts = 0
        let bridge = BrowserBridge(
            session: session, pairing: BrowserPairing(service: service),
            confirmPairing: { _, _ in
                prompts += 1
                // a prompt while another one shows answers at once, so a missing guard fails instead of hanging
                guard answer == nil else { return false }
                return await withCheckedContinuation { answer = $0 }
            },
            openMainWindow: {}, openGenerator: {}, defaults: defaults)
        func pair(_ id: Int) async throws -> String? {
            let request = try JSONSerialization.data(withJSONObject: ["id": id, "type": "pair", "code": "123456"])
            let data = await bridge.handle(request, on: BrowserBridge.Connection())
            return try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])["error"] as? String
        }
        let first = Task { try await pair(1) }
        while answer == nil { await Task.yield() }
        // a second prompt while the first shows: refused without asking
        let second = try await pair(2)
        XCTAssertEqual(second, "denied")
        XCTAssertEqual(prompts, 1)
        answer?.resume(returning: false)
        let firstError = try await first.value
        XCTAssertEqual(firstError, "denied")
        // the prompt is closed again: the next request asks
        answer = nil
        let third = Task { try await pair(3) }
        while answer == nil { await Task.yield() }
        XCTAssertEqual(prompts, 2)
        answer?.resume(returning: true)
        let thirdError = try await third.value
        XCTAssertNil(thirdError)
    }

    func testStateChangePushesStatusToAuthenticatedConnections() async throws {
        var events: [Data] = []
        var unauthenticated: [Data] = []
        connection.send = { events.append($0) }
        try await authenticate()
        let other = BrowserBridge.Connection()
        other.send = { unauthenticated.append($0) }
        _ = await bridge.handle(Data(#"{"id":1,"type":"hello"}"#.utf8), on: other)

        session.lock()
        let deadline = Date().addingTimeInterval(5)
        while events.isEmpty, Date() < deadline { await Task.yield() }
        let event = try XCTUnwrap(JSONSerialization.jsonObject(with: XCTUnwrap(events.last)) as? NSDictionary)
        XCTAssertEqual(event["event"] as? String, "status")
        XCTAssertEqual(event["state"] as? String, "locked")
        XCTAssertEqual(unauthenticated, [])

        // re-armed: the next change is pushed too
        await session.unlock(fileURL: try XCTUnwrap(session.fileURL), password: "weakbox-test", keyfileURL: nil)
        func lastState() -> String? {
            events.last.flatMap { try? JSONSerialization.jsonObject(with: $0) as? [String: Any] }?["state"] as? String
        }
        while lastState() != "unlocked", Date() < deadline { await Task.yield() }
        let unlocked = try XCTUnwrap(JSONSerialization.jsonObject(with: XCTUnwrap(events.last)) as? NSDictionary)
        XCTAssertEqual(unlocked["state"] as? String, "unlocked")
    }
}
