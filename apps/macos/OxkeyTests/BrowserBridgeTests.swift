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
    private var nextId = 0

    override func setUp() async throws {
        session = await unlocked(try tempCopy())
        defaults = testDefaults()
        bridge = BrowserBridge(
            session: session, pairing: BrowserPairing(service: service),
            confirmPairing: { browser, _ in
                self.prompted.append(browser)
                return self.approve
            },
            openMainWindow: {}, openGenerator: {}, defaults: defaults)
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
}
