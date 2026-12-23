import AppKit
import Foundation
import OxkeyKit

/// Answers the browser extension's requests: one JSON request in, one JSON response out
/// (`{"id","ok":true,"result"}` or `{"id","ok":false,"error":"<code>"}`). The socket owns the
/// connections; this type only decides.
///
/// - Only `hello`, `auth` and `pair` work before the connection authenticated; the rest answer `unpaired`.
/// - `status`, `unlock`, `generate` and `open_generator` also work while the database is locked
///   (the generator needs no database); every other request answers `locked` then.
/// - A request that is no JSON, lacks a required field or has an unknown type answers `invalid`,
///   under its `id` if that could be read, else under id 0.
/// - Only `credentials` and `generate` return a password; entry lists and errors never do.
/// - Every change of the lock state goes to each authenticated connection as `statusEvent`.
@MainActor
final class BrowserBridge {
    final class Connection {
        /// Name of the browser app (from the host's relay frame), shown in the pairing prompt.
        var browser = ""
        /// From the last `hello`; the next `auth` uses it up, whatever its outcome.
        var nonce: Data?
        /// Set by a successful `auth`: the connection may send every request.
        var pairingId: String?
        /// Delivers an event to the extension; set by the socket glue.
        var send: (Data) -> Void = { _ in }
    }

    private let session: VaultSession
    private let pairing: BrowserPairing
    private let confirmPairing: (_ browser: String, _ code: String) async -> Bool
    private let openMainWindow: () -> Void
    private let openGenerator: () -> Void
    private let openEntry: (_ id: String) -> Void
    private let openSearch: (_ query: String) -> Void
    private let confirmOwner: (_ reason: String) async -> Bool
    private let defaults: UserDefaults
    /// Off: the extension falls back to the browser's own passkey dialog (it treats "invalid" and an empty list as "not here").
    private var passkeysOn: Bool { defaults.bool(forKey: Preferences.browserPasskeys) }
    private let decoder = JSONDecoder()
    private let encoder = JSONEncoder()

    /// Entries filled or copied through the browser, newest first, at most 10.
    private var recent: [String] = []
    /// Entries created by `save_login` since the unlock: the only ones `discard_entry` may delete,
    /// so a hijacked extension cannot delete older entries. Memory only, never stored in the entry.
    private var created: Set<String> = []
    /// The `session.attempt` that `recent` and `created` belong to. Every lock and unlock bumps it,
    /// so both are dropped once the database was locked, before anything reads them again.
    private var unlockAttempt: Int?
    /// Connections that authenticated once; the ones still holding a `pairingId` get status events.
    private let authenticated = NSHashTable<Connection>.weakObjects()
    /// A pairing prompt is showing: further `pair` requests are denied instead of stacking prompts.
    private var prompting = false
    /// A passkey Touch ID sheet is showing: a second request (a page calling twice) is denied, not stacked.
    private var passkeyPrompting = false

    /// `confirmOwner` for one passkey request at a time.
    private func confirmPasskey(_ reason: String) async throws {
        guard !passkeyPrompting else { throw Failure.denied }
        passkeyPrompting = true
        defer { passkeyPrompting = false }
        guard await confirmOwner(reason) else { throw Failure.denied }
    }

    init(session: VaultSession, pairing: BrowserPairing,
         confirmPairing: @escaping (_ browser: String, _ code: String) async -> Bool,
         openMainWindow: @escaping () -> Void, openGenerator: @escaping () -> Void,
         openEntry: @escaping (_ id: String) -> Void = { _ in },
         openSearch: @escaping (_ query: String) -> Void = { _ in },
         confirmOwner: @escaping (_ reason: String) async -> Bool = { await TouchIDStore.confirmOwner(reason: $0) },
         defaults: UserDefaults = .standard) {
        self.confirmOwner = confirmOwner
        self.session = session
        self.pairing = pairing
        self.confirmPairing = confirmPairing
        self.openMainWindow = openMainWindow
        self.openGenerator = openGenerator
        self.openEntry = openEntry
        self.openSearch = openSearch
        self.defaults = defaults
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        encoder.keyEncodingStrategy = .convertToSnakeCase
        observeState()
    }

    /// A connection for the host's first frame `{"relay":{"caller","browser"}}`; nil for anything else.
    func connection(relay frame: Data) -> Connection? {
        guard let relay = try? decoder.decode(Relay.self, from: frame) else { return nil }
        let connection = Connection()
        connection.browser = relay.relay.browser
        return connection
    }

    /// Deletes the pairing and logs out every connection that authenticated with it.
    func removePairing(id: String) {
        pairing.remove(id: id)
        for connection in authenticated.allObjects where connection.pairingId == id {
            connection.pairingId = nil
        }
    }

    /// Pushes `statusEvent` after every change of `session.state`; re-armed after each change.
    private func observeState() {
        withObservationTracking {
            _ = session.state
        } onChange: { [weak self] in
            Task { @MainActor in
                guard let self else { return }
                let event = self.statusEvent
                for connection in self.authenticated.allObjects where connection.pairingId != nil {
                    connection.send(event)
                }
                self.observeState()
            }
        }
    }

    /// `{"event":"status","state":"locked"|"unlocked","database":<file name>|null}`
    var statusEvent: Data {
        (try? encoder.encode(status(event: true))) ?? Data()
    }

    func handle(_ request: Data, on connection: Connection) async -> Data {
        let id = (try? decoder.decode(RequestId.self, from: request))?.id ?? 0
        var reply: Reply
        do {
            let parsed = try decoder.decode(Request.self, from: request)
            reply = Reply(id: id, result: try await respond(parsed, connection))
        } catch {
            reply = Reply(id: id, error: Self.code(for: error))
        }
        // a frame over the limit would close the connection: answer with an error instead
        if let data = try? encoder.encode(reply), data.count <= NativeFrame.maxLength { return data }
        reply = Reply(id: id, error: Failure.invalid.rawValue)
        return (try? encoder.encode(reply)) ?? Data()
    }

    // MARK: Requests

    private func respond(_ r: Request, _ connection: Connection) async throws -> any Encodable {
        // 1. allowed before auth
        switch r.type {
        case "hello":
            let nonce = Data((0..<32).map { _ in UInt8.random(in: .min ... .max) })
            connection.nonce = nonce
            return ["nonce": nonce]
        case "auth":
            let nonce = connection.nonce
            connection.nonce = nil
            connection.pairingId = nil
            guard let nonce, let id = r.pairingId, let mac = r.mac.flatMap({ Data(base64Encoded: $0) }),
                  pairing.verify(id: id, nonce: nonce, mac: mac) else { throw Failure.unpaired }
            connection.pairingId = id
            authenticated.add(connection)
            return status()
        case "pair":
            let code = try need(r.code)
            guard code.count == 6, code.allSatisfy({ ("0"..."9").contains($0) }) else { throw Failure.invalid }
            let browser = connection.browser.isEmpty ? "Browser" : connection.browser
            guard !prompting else { throw Failure.denied }
            prompting = true
            let approved = await confirmPairing(browser, code)
            prompting = false
            guard approved else { throw Failure.denied }
            let (id, secret) = try pairing.pair(browser: browser)
            return Paired(pairingId: id, secret: secret)
        default:
            break
        }
        guard connection.pairingId != nil else { throw Failure.unpaired }

        // 2. no database needed
        switch r.type {
        case "status":
            return status()
        case "unlock":
            // returns at once; the status event follows the unlock
            if session.state != .unlocked {
                Task { await session.unlockInteractively(openMainWindow: openMainWindow) }
            }
            return status()
        case "generate":
            guard let kind = r.kind.flatMap(GeneratorSettings.Kind.init(rawValue:)) else { throw Failure.invalid }
            return ["password": try GeneratorSettings.load(defaults).generate(kind)]
        case "open_generator":
            openGenerator()
            return [String: String]()
        default:
            break
        }
        guard session.state == .unlocked else { throw Failure.locked }
        if unlockAttempt != session.attempt {
            recent = []
            created = []
            unlockAttempt = session.attempt
        }

        // 3. the open database
        switch r.type {
        case "entries_for_url":
            return Entries(session.entriesForURL(try need(r.url)), icon: iconURI)
        case "search":
            return Entries(session.search(try need(r.query)).prefix(50), icon: iconURI)
        case "recent":
            return Entries(recentEntries(), icon: iconURI)
        case "credentials":
            let entry = try entry(r, checkSite: true)
            remember(entry.id)
            return ["username": entry.username, "password": entry.password]
        case "totp":
            let entry = try entry(r, checkSite: true)
            guard let code = try? totp(fields: entry.customFields, unixTime: UInt64(Date.now.timeIntervalSince1970))
            else { throw Failure.notFound }
            remember(entry.id)
            return Totp(code: code.code, period: code.period, remaining: code.remaining)
        case "copy":
            let field: VaultSession.CopyField = switch r.field {
            case "username": .username
            case "password": .password
            case "totp": .oneTimeCode
            default: throw Failure.invalid
            }
            let entry = try entry(r, checkSite: false)
            guard session.copy(field, ofEntry: entry.id) else { throw Failure.notFound }
            remember(entry.id)
            return [String: String]()
        case "groups":
            guard let root = session.root else { throw Failure.locked }
            return ["root": GroupTree(root, skipping: session.recycleBinId)]
        case "check_login":
            return Kinded(try session.checkLogin(
                url: need(r.url), username: need(r.username), password: need(r.password), generatedId: r.generatedId))
        case "save_login":
            let saved = try session.saveLogin(LoginDraft(
                url: need(r.url), title: r.title, username: need(r.username), password: need(r.password),
                groupId: r.groupId, entryId: r.entryId))
            if case .created(let id) = saved { created.insert(id) }
            return Kinded(saved)
        case "add_login_url":
            return Kinded(try session.addLoginURL(
                entryId: need(r.entryId), url: need(r.url), username: need(r.username), password: need(r.password)))
        case "passkey_list":
            guard passkeysOn else { return ["passkeys": [PasskeyChoice]()] }
            let found = try session.passkeys(url: need(r.url), rpId: need(r.rpId), allowIds: r.allowIds ?? [])
            return ["passkeys": found.map(PasskeyChoice.init)]
        case "passkey_assert":
            guard passkeysOn else { throw Failure.invalid }
            let hash = try need(r.clientDataHash.flatMap { Data(base64Encoded: $0) })
            let (url, rpId) = try (need(r.url), need(r.rpId))
            // fails before any prompt for a site the passkeys do not fit
            let matches = try session.passkeys(url: url, rpId: rpId, allowIds: r.allowIds ?? [])
            // the extension names the entry (the user picked it there); without one, only a single
            // candidate is unambiguous
            let id: String
            if let given = r.entryId {
                guard matches.contains(where: { $0.entryId == given }) else { throw Failure.notFound }
                id = given
            } else if matches.count == 1 {
                id = matches[0].entryId
            } else {
                throw matches.isEmpty ? Failure.notFound : Failure.invalid
            }
            try await confirmPasskey("sign in to \(rpId) with a passkey")
            // the user may have locked the database while the prompt was showing
            guard session.state == .unlocked else { throw Failure.locked }
            return AssertionReply(try session.passkeyAssertion(entryId: id, url: url, rpId: rpId, clientDataHash: hash))
        case "passkey_create":
            guard passkeysOn else { throw Failure.invalid }
            let (url, rpId) = try (need(r.url), need(r.rpId))
            // fails before the prompt for a site the relying party does not fit
            _ = try session.passkeys(url: url, rpId: rpId, allowIds: [])
            try await confirmPasskey("create a passkey for \(rpId)")
            guard session.state == .unlocked else { throw Failure.locked }
            return CreatedReply(try session.createPasskey(
                url: url, rpId: rpId, rpName: r.rpName ?? "", userName: r.userName ?? "",
                userHandle: r.userHandle ?? ""))
        case "open_entry":
            let entry = try entry(r, checkSite: false)
            openEntry(entry.id)
            return [String: String]()
        case "open_search":
            openSearch(r.query ?? "")
            return [String: String]()
        case "discard_entry":
            let id = try need(r.entryId)
            guard created.contains(id) else { throw Failure.denied }
            try session.deleteEntry(id: id)
            created.remove(id)
            return [String: String]()
        default:
            throw Failure.invalid
        }
    }

    /// The requested entry. Gone or in the recycle bin: `not_found` (checked first, so `confirmed`
    /// cannot reach it). With `checkSite`, it must be one of the entries for `url`, unless the user
    /// picked it in the popup (`confirmed`).
    private func entry(_ r: Request, checkSite: Bool) throws -> EntryDetail {
        let id = try need(r.entryId)
        let url = try checkSite ? need(r.url) : ""
        guard let entry = session.entry(id: id), !session.isInRecycleBin(groupId: entry.groupId) else {
            throw Failure.notFound
        }
        if checkSite, r.confirmed != true, !session.entriesForURL(url).contains(where: { $0.id == id }) {
            throw Failure.siteMismatch
        }
        return entry
    }

    private func remember(_ id: String) {
        recent.removeAll { $0 == id }
        recent.insert(id, at: 0)
        recent = Array(recent.prefix(10))
    }

    /// `recent` as summaries, without entries deleted since.
    private var iconCache: [EntryIcon: String] = [:]

    /// The entry icon as a transparent PNG data URI (the extension shows it as an `<img>`), nil
    /// for the default key icon. Built-in icons are the app's SF Symbols in the accent orange.
    private func iconURI(_ icon: EntryIcon) -> String? {
        if icon == .builtin(index: 0) { return nil }
        if let cached = iconCache[icon] { return cached }
        let image: NSImage?
        switch icon {
        case .custom(let id):
            image = session.iconImage(id: id)
        case .builtin(let index):
            let orange = NSColor(red: 1, green: 0.604, blue: 0.302, alpha: 1)
            let config = NSImage.SymbolConfiguration(pointSize: 96, weight: .regular)
                .applying(.init(paletteColors: [orange]))
            image = NSImage(systemSymbolName: EntryIconView.symbol(for: index), accessibilityDescription: nil)?
                .withSymbolConfiguration(config)
        }
        guard let png = image.flatMap(IconImage.png128) else { return nil }
        let uri = "data:image/png;base64," + png.base64EncodedString()
        iconCache[icon] = uri
        return uri
    }

    private func recentEntries() -> [EntrySummary] {
        var byId: [String: EntrySummary] = [:]
        func collect(_ group: GroupNode) {
            guard group.id != session.recycleBinId else { return }
            for entry in group.entries { byId[entry.id] = entry }
            group.children.forEach(collect)
        }
        session.root.map(collect)
        return recent.compactMap { byId[$0] }
    }

    private func status(event: Bool = false) -> Status {
        Status(event: event ? "status" : nil, state: session.state == .unlocked ? "unlocked" : "locked",
               database: session.fileURL?.lastPathComponent)
    }

    private func need<T>(_ value: T?) throws -> T {
        guard let value else { throw Failure.invalid }
        return value
    }

    private static func code(for error: Error) -> String {
        switch error {
        case let failure as Failure: failure.rawValue
        case VaultError.NotFound: Failure.notFound.rawValue
        default: Failure.invalid.rawValue
        }
    }
}

// MARK: JSON

private enum Failure: String, Error {
    case unpaired, denied, locked, invalid
    case notFound = "not_found"
    case siteMismatch = "site_mismatch"
}

private struct Relay: Decodable {
    struct Caller: Decodable {
        let caller: String
        let browser: String
    }
    let relay: Caller
}

private struct RequestId: Decodable {
    let id: Int?
}

/// Every request type in one: the fields a type does not use stay nil.
private struct Request: Decodable {
    let id: Int
    let type: String
    var pairingId: String?
    var mac: String?
    var code: String?
    var url: String?
    var query: String?
    var entryId: String?
    var confirmed: Bool?
    var field: String?
    var kind: String?
    var title: String?
    var username: String?
    var password: String?
    var generatedId: String?
    var groupId: String?
    var rpId: String?
    var allowIds: [String]?
    var clientDataHash: String?
    var rpName: String?
    var userName: String?
    var userHandle: String?
}

private struct Reply: Encodable {
    let id: Int
    var result: (any Encodable)?
    var error: String?

    enum CodingKeys: String, CodingKey { case id, ok, result, error }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encode(id, forKey: .id)
        try c.encode(error == nil, forKey: .ok)
        if let error {
            try c.encode(error, forKey: .error)
        } else if let result {
            try c.encode(result, forKey: .result)
        }
    }
}

private struct Status: Encodable {
    let event: String?
    let state: String
    let database: String?

    enum CodingKeys: String, CodingKey { case event, state, database }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        try c.encodeIfPresent(event, forKey: .event)
        try c.encode(state, forKey: .state)
        try c.encode(database, forKey: .database) // null, not left out
    }
}

private struct Paired: Encodable {
    let pairingId: String
    let secret: Data // base64
}

private struct Totp: Encodable {
    let code: String
    let period: UInt32
    let remaining: UInt32
}

/// `EntrySummary`; `icon` is a PNG data URI, nil for the default key icon (the extension draws a
/// letter tile) and where lists carry no icons.
private struct Summary: Encodable {
    let id, title, username, url: String
    let hasTotp: Bool
    var icon: String?

    init(_ e: EntrySummary, icon: String? = nil) {
        (id, title, username, url, hasTotp, self.icon) = (e.id, e.title, e.username, e.url, e.hasTotp, icon)
    }
}

/// `PasskeyMatch`: what the extension shows to pick from. No key material.
private struct PasskeyChoice: Encodable {
    let entryId, title, username, credentialId: String

    init(_ m: PasskeyMatch) {
        (entryId, title, username, credentialId) = (m.entryId, m.title, m.username, m.credentialId)
    }
}

/// `PasskeyAssertion`: the two byte fields are base64 (`Data`).
private struct AssertionReply: Encodable {
    let credentialId, userHandle: String
    let authenticatorData, signature: Data

    init(_ a: PasskeyAssertion) {
        (credentialId, userHandle) = (a.credentialId, a.userHandle)
        (authenticatorData, signature) = (a.authenticatorData, a.signature)
    }
}

/// `PasskeyCreated`: the byte fields are base64 (`Data`).
private struct CreatedReply: Encodable {
    let entryId, credentialId: String
    let authenticatorData, publicKey, attestationObject: Data

    init(_ c: PasskeyCreated) {
        (entryId, credentialId) = (c.entryId, c.credentialId)
        (authenticatorData, publicKey, attestationObject) = (c.authenticatorData, c.publicKey, c.attestationObject)
    }
}

private struct Entries: Encodable {
    let entries: [Summary]

    init(_ list: some Sequence<EntrySummary>, icon: (EntryIcon) -> String?) {
        entries = list.map { Summary($0, icon: icon($0.icon)) }
    }
}

private struct GroupTree: Encodable {
    let id, name: String
    let children: [GroupTree]

    init(_ node: GroupNode, skipping recycleBin: String?) {
        (id, name) = (node.id, node.name)
        children = node.children.filter { $0.id != recycleBin }.map { GroupTree($0, skipping: recycleBin) }
    }
}

/// `LoginCheck` / `LoginSaved` as `{"kind":"<variant>", ...fields}`.
private struct Kinded: Encodable {
    let kind: String
    var entryId: String?
    var generatedId: String?
    var candidates: [Summary]?

    init(_ check: LoginCheck) {
        switch check {
        case .new:
            kind = "new"
        case .unchanged(let id):
            kind = "unchanged"; entryId = id
        case .changed(let list):
            kind = "changed"; candidates = list.map { Summary($0) }
        case .knownElsewhere(let list):
            // "new" with candidates: an older extension still shows its normal save card
            kind = "new"; candidates = list.map { Summary($0) }
        case .generated(let id):
            kind = "generated"; entryId = id
        case .replacesExisting(let generated, let list):
            kind = "replaces_existing"; generatedId = generated; candidates = list.map { Summary($0) }
        }
    }

    init(_ saved: LoginSaved) {
        switch saved {
        case .created(let id): kind = "created"; entryId = id
        case .updated(let id): kind = "updated"; entryId = id
        case .unchanged(let id): kind = "unchanged"; entryId = id
        }
    }
}
