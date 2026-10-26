# Browser Extension (via the Mac app) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A keyboard-first MV3 extension for Brave, Helium, ungoogled-Chromium and Firefox that fills, generates and saves logins and one-time codes from the running Oxkey Mac app over native messaging.

**Architecture:** Matching and the save/update decision live in the Rust core (`core/src/autofill.rs`, `Vault`), so macOS AutoFill and a later server/WASM source share them. The Mac app gets a `BrowserBridge` (unix socket server, pairing with an HMAC challenge, request handlers on top of `VaultSession`) and a tiny `oxkey-native-host` relay in its bundle. The extension (plain JS, no bundler) talks to the bridge only through the protocol below; its UI pieces (dropdown, save card) are extension pages in iframes.

**Tech Stack:** Rust (oxkey-core, UniFFI 0.32), Swift 6 / SwiftUI / CryptoKit / POSIX sockets, XcodeGen, WebExtensions MV3 (`chrome.*` / `browser.*` promise APIs), `node --test` + jsdom (MIT, dev only).

**Spec:** `docs/specs/2026-10-23-browser-extension.md` (source of truth; read all of it, including "Decisions from the design review" and "Calls made by me"). Wireframes: `.superpowers/brainstorm/23529-1792770878/content/{inline-fill,save-generate,popup}.html` (layout and behaviour only).

## Global Constraints

- Clean-room, MIT. Do not read KeePassXC-Browser, Strongbox, MacPass, KeePassium or other GPL code. Official browser docs (MDN, developer.chrome.com) and permissive sources are fine.
- No MPL-2.0 (or GPL/AGPL) dependency in the extension, including the `webextension-polyfill`. Dev-only dependencies must be MIT/ISC/BSD/Apache. No `web-ext` (MPL) either.
- Format, crypto, matching and edit logic live in `core/`. DOM heuristics stay in `extension/`. Swift code only wires.
- The core stays platform-neutral (CI runs it on Linux). The app keeps running without App Sandbox.
- Ports are part of the site: effective port = explicit port, else scheme default (http 80, https 443); a bare domain without scheme and port is default. `:5005` never fits `:4005` or the plain host; an entry without port fits only default-port pages. Parent-domain rule stays, port compared too. Applies to every caller, including macOS AutoFill.
- Anti-goals: nothing that needs the mouse; no fill without a user action; never send the whole vault or unrequested passwords to the browser; no dropdown a page can read, restyle, cover or click.
- Fill data travels background → content script of that tab and frame only (`tabs.sendMessage` with `frameId`), never through `window.postMessage`. The background takes page URLs from `sender.tab`/`sender.url`, never from a payload.
- The background connects to the native host only on a user action (field icon, shortcut, popup, save card). Browser start and page loads never launch or unlock the app.
- Pending saves live in `storage.session` only, expire after 30 minutes.
- Browser integration is off by default (Settings). Copy goes through the app's `Clipboard`.
- Feature workflow from `CLAUDE.md`: work on `feat/browser-extension`, `make test` + `make build` before every commit that touches Swift or the core, Conventional Commits whose body explains user-visible behaviour, `graphify update .` after code changes, never push without asking. Merge into `main` with `--ff-only` only after asking.

## Review Focus

1. **An entry disappears between list and fill** (deleted, moved to the recycle bin or edited in the Mac app while the dropdown is open): the fill gets `not_found`, nothing is filled, the dropdown reloads. Test: Task 6 `testCredentialsForEntryInRecycleBinIsNotFound`.
2. **The app locks or quits while the dropdown, card or popup shows entries**: everything shown is dropped and "Oxkey is locked" / "Oxkey is not running" appears; requests in flight fail instead of hanging. Test: Task 8 `disconnect rejects pending requests` and `locked status event clears entries`.
3. **Username differs only in case or surrounding spaces at submit** (`" Me@Example.com"` vs entry `me@example.com`): same login (`Changed`/`Unchanged`), not a duplicate `New`. Test: Task 3 `check_login_ignores_username_case_and_spaces`.
4. **A search returns more entries than fit in one native-messaging frame** (host → browser is capped at 1 MB; large vault, query `a`): results are capped, the connection survives. Test: Task 6 `testSearchCapsResults`.
5. **IDN host**: browsers report `https://xn--bcher-kva.de` while the entry says `https://bücher.de`; they must match. Test: Task 1 `url_site_normalizes_idn_to_ascii`.

## Protocol (shared interface of Tasks 5–15)

Native messaging frames: 4-byte little-endian length + UTF-8 JSON. Host ↔ app on the socket: the same framing. Max frame 1 MiB in both directions (`NativeFrame.maxLength = 1 << 20`); a larger frame closes the connection.

First frame on every socket connection, host → app: `{"relay":{"caller":"<argv origin>","browser":"<parent app name>"}}`. `caller` is `argv[1]` for Chromium (`chrome-extension://<id>/`) and `argv[2]` for Firefox (the add-on ID). `browser` is the localized name of the parent process's app bundle (e.g. "Brave Browser"), used in the pairing prompt only.

Requests (extension → app): `{"id":<int>,"type":"<type>", ...fields}` with snake_case fields. Responses: `{"id":<int>,"ok":true,"result":{...}}` or `{"id":<int>,"ok":false,"error":"<code>"}`. Events (app → extension, no `id`): `{"event":"status","state":"locked"|"unlocked","database":"<file name>"|null}`.

Error codes: `unpaired`, `denied`, `locked`, `not_found`, `site_mismatch`, `invalid`, `app_unavailable` (sent by the host when it cannot reach the app).

| type | fields | result | notes |
|---|---|---|---|
| `hello` | – | `{nonce}` (base64, 32 random bytes, one per connection) | allowed before auth |
| `auth` | `pairing_id`, `mac` (base64 HMAC-SHA256(secret, nonce bytes)) | `{state, database}` | allowed before auth; wrong → `unpaired` |
| `pair` | `code` (6 digits the extension shows) | `{pairing_id, secret}` (base64, 32 bytes) | allowed before auth; app prompts "Pair <browser>?" with the code; no → `denied` |
| `status` | – | `{state, database}` | |
| `unlock` | – | `{state, database}` | Touch ID, else main window; returns at once; the `status` event follows on unlock |
| `entries_for_url` | `url` | `{entries: EntrySummary[]}` | |
| `search` | `query` | `{entries}` | max 50 |
| `recent` | – | `{entries}` | entries filled/copied through the browser, newest first, max 10, cleared on lock |
| `credentials` | `entry_id`, `url`, `confirmed?` | `{username, password}` | `site_mismatch` unless the entry fits `url` or `confirmed` is true |
| `totp` | `entry_id`, `url`, `confirmed?` | `{code, period, remaining}` | same site rule; no TOTP → `not_found` |
| `copy` | `entry_id`, `field`: `username`/`password`/`totp` | `{}` | app clipboard |
| `generate` | `kind`: `password`/`passphrase` | `{password}` | app's `generator.*` settings |
| `open_generator` | – | `{}` | opens the app's generator window |
| `groups` | – | `{root: Group}`; `Group = {id, name, children: Group[]}` | |
| `check_login` | `url`, `username`, `password`, `generated_id?` | `LoginCheck` as JSON (see Task 3), e.g. `{"kind":"changed","candidates":[...]}` | |
| `save_login` | `url`, `title?`, `username`, `password`, `group_id?`, `entry_id?` | `{kind: "created"/"updated"/"unchanged", entry_id}` | through `mutate {}` |
| `discard_entry` | `entry_id` | `{}` | only entries created through `save_login` since the last unlock (kept in memory, cleared on lock); else `denied` |

`EntrySummary` JSON: `{id, title, username, url, has_totp}` (no icon, no password). Core enums (`LoginCheck`, `LoginSaved`) encode as `{"kind":"<variant in snake_case>", ...variant fields in snake_case}`, e.g. `{"kind":"replaces_existing","generated_id":"…","candidates":[…]}`.

---

### Task 1: Core: ports are part of the site

**Files:**
- Modify: `core/src/autofill.rs` (whole file), `core/src/vault.rs:285-314` (`entries_for_url`, `credential_identities`), `core/src/model.rs:26-32` (doc of `CredentialIdentity.host`), `core/Cargo.toml`
- Test: `core/src/autofill.rs` (unit tests), `core/tests/autofill.rs`

**Interfaces:**
- Produces (crate-internal, used by Task 3):
  - `pub(crate) struct Site { pub host: String, pub port: Option<u16> }` (`Debug, Clone, PartialEq, Eq`). `host`: lowercased, ASCII (punycode) form, no trailing dot, no leading `www.`. `port`: `None` = default port.
  - `pub(crate) fn url_site(url: &str) -> Option<Site>` (replaces `url_host`)
  - `pub(crate) fn site_matches(entry: &Site, page: &Site) -> bool` (`host_matches` on the hosts, then `entry.port == page.port`)
  - `impl Site { pub fn label(&self) -> String }`: `example.com`, `host:5005`, `[::1]:8443`, `::1`
  - `pub(crate) fn new_entry_url(url: &str) -> Option<String>`: `"{scheme}://{label}"`, scheme lowercased from the URL, `https` for a bare domain
- `CredentialIdentity.host` becomes `Site::label()` (carries a non-default port). Swift callers stay unchanged.
- `entries_for_url`: entries whose site host equals the page's host come first, then parent-domain entries; tree order inside each group.

- [ ] **Step 1: Write the failing unit tests** in `core/src/autofill.rs`, replacing `url_host_reads_web_addresses_and_bare_domains` (keep its non-port assertions, now via `url_site(..).map(|s| s.host)`, except `bücher.de`, which now yields its punycode form):

```rust
fn site(host: &str, port: Option<u16>) -> Option<Site> { Some(Site { host: host.into(), port }) }

#[test]
fn url_site_reads_explicit_and_default_ports() {
    assert_eq!(url_site("https://host.ts.net:5005/x"), site("host.ts.net", Some(5005)));
    assert_eq!(url_site("http://host.ts.net:4005"), site("host.ts.net", Some(4005)));
    assert_eq!(url_site("HTTPS://Example.com:443/login"), site("example.com", None));
    assert_eq!(url_site("http://example.com:80"), site("example.com", None));
    assert_eq!(url_site("http://example.com:443"), site("example.com", Some(443)));
    assert_eq!(url_site("https://example.com:80"), site("example.com", Some(80)));
    assert_eq!(url_site("example.com"), site("example.com", None));
    assert_eq!(url_site("example.com:443"), site("example.com", None));
    assert_eq!(url_site("example.com:8443"), site("example.com", Some(8443)));
    assert_eq!(url_site("https://[::1]:8443/"), site("::1", Some(8443)));
    assert_eq!(url_site("https://[::1]/"), site("::1", None));
    assert_eq!(url_site("http://user:pw@example.com:8080/"), site("example.com", Some(8080)));
    assert_eq!(url_site("https://example.com:/"), site("example.com", None));
    assert_eq!(url_site("https://example.com:99999/"), None);
    assert_eq!(url_site("https://example.com:12ab/"), None);
}

#[test]
fn url_site_normalizes_idn_to_ascii() {
    assert_eq!(url_site("https://bücher.de"), url_site("https://xn--bcher-kva.de"));
    assert_eq!(url_site("https://bücher.de").unwrap().host, "xn--bcher-kva.de");
}

#[test]
fn site_matches_compares_ports() {
    let m = |e: &str, p: &str| site_matches(&url_site(e).unwrap(), &url_site(p).unwrap());
    assert!(m("https://host.ts.net:5005", "https://host.ts.net:5005/a"));
    assert!(!m("https://host.ts.net:5005", "https://host.ts.net:4005"));
    assert!(!m("https://host.ts.net:5005", "https://host.ts.net"));
    assert!(!m("https://host.ts.net", "https://host.ts.net:5005"));
    assert!(m("example.com", "https://example.com:443"));
    assert!(m("https://example.com:443", "https://login.example.com"));
    assert!(m("example.com:8443", "https://login.example.com:8443"));
    assert!(!m("example.com:8443", "https://login.example.com"));
    assert!(m("https://[::1]:8443", "https://[::1]:8443/x"));
    assert!(!m("https://[::1]:8443", "https://[::1]:8444"));
    assert!(!m("192.168.1.1:8080", "192.168.1.1"));
}

#[test]
fn labels_and_new_entry_urls_keep_the_port() {
    assert_eq!(url_site("https://host.ts.net:5005/x").unwrap().label(), "host.ts.net:5005");
    assert_eq!(url_site("https://www.example.com:443").unwrap().label(), "example.com");
    assert_eq!(url_site("https://[::1]:8443").unwrap().label(), "[::1]:8443");
    assert_eq!(new_entry_url("https://host.ts.net:5005/login?x=1"), Some("https://host.ts.net:5005".into()));
    assert_eq!(new_entry_url("HTTP://Example.com/a"), Some("http://example.com".into()));
    assert_eq!(new_entry_url("example.com"), Some("https://example.com".into()));
    assert_eq!(new_entry_url("cmd://x"), None);
}
```

`host_matches_same_host_and_parent_domains_only` stays unchanged.

- [ ] **Step 2: Write the failing integration tests** in `core/tests/autofill.rs`: change `entries_for_url_matches_host_and_parent_domains` so `https://login.example.com/x` yields `["Login only", "Example"]` (exact host first), and add:

```rust
#[test]
fn entries_for_url_tell_ports_apart() {
    let v = open();
    add(&v, "Jellyfin", "me", "https://host.ts.net:5005");
    add(&v, "Grafana", "me", "https://host.ts.net:4005/login");
    add(&v, "Plain", "me", "host.ts.net");
    assert_eq!(titles(&v, "https://host.ts.net:5005/web"), ["Jellyfin"]);
    assert_eq!(titles(&v, "https://host.ts.net:4005/"), ["Grafana"]);
    assert_eq!(titles(&v, "https://host.ts.net/"), ["Plain"]);
    assert_eq!(titles(&v, "https://host.ts.net:443/"), ["Plain"]);
}

#[test]
fn credential_identities_carry_non_default_ports() {
    let v = open();
    let id = add(&v, "Jellyfin", "me", "https://host.ts.net:5005");
    assert!(v.credential_identities().contains(&CredentialIdentity {
        entry_id: id, host: "host.ts.net:5005".into(), username: "me".into(),
    }));
}
```

- [ ] **Step 3: Run to verify they fail**

Run: `cargo test -p oxkey-core autofill`
Expected: compile errors (`url_site`, `Site`, `site_matches`, `new_entry_url` not found).

- [ ] **Step 4: Implement** in `core/src/autofill.rs`: add `idna = "1"` (MIT/Apache-2.0) to `core/Cargo.toml` and map the host with `idna::domain_to_ascii` (IP literals skip it; a host it rejects gives `None`). Port: everything after the last `:` outside `[...]`; empty means default; non-digits or > 65535 give `None`. Default ports: `http` 80, `https` 443, no scheme: 80 and 443. Update the module doc (no longer AutoFill only). In `vault.rs` switch both methods to `url_site`/`site_matches`/`label()` and sort the hits stably by "exact host first". Fix `CredentialIdentity.host`'s doc ("host of the entry's URL, without `www.`, with `:port` when not the default").

- [ ] **Step 5: Run the tests**

Run: `cargo test -p oxkey-core`
Expected: all PASS.

- [ ] **Step 6: Commit** (after `make test` and `make build`, since AutoFill behaviour changed)

```bash
git add core/ Cargo.lock
git commit -m "feat(core): ports are part of the site when matching entries" -m "host:5005 and host:4005 are different sites now. An entry without a port only fits default-port pages, one with a port only that port. Applies to browser lookups and macOS AutoFill suggestions; entries for the exact host are offered before parent-domain entries. IDN hosts match in their punycode form."
```

---

### Task 2: Core: `EntrySummary.has_totp`

**Files:**
- Modify: `core/src/model.rs` (`EntrySummary`), `core/src/vault.rs:1145` (`entry_summary`) and `:1178` (`entry_detail`), `core/src/totp.rs`
- Test: `core/tests/edit.rs` (or the file holding the TOTP integration tests: `grep -l totp core/tests`)

**Interfaces:**
- Produces: `EntrySummary.has_totp: bool` (true when the custom fields hold TOTP settings that parse). Swift sees `hasTotp`.
- `pub(crate) fn has_totp(fields: &[CustomField]) -> bool` in `totp.rs` = `matches!(config(fields), Ok(Some(_)))`.

- [ ] **Step 1: Write the failing test** `summaries_say_whether_an_entry_has_totp`: one entry with custom field `otp` = `otpauth://totp/x?secret=JBSWY3DPEHPK3PXP`, one without, one with `otp` = `garbage`; via `v.root().entries` assert `has_totp` true / false / false.
- [ ] **Step 2: Run** `cargo test -p oxkey-core summaries_say` → compile error (no field).
- [ ] **Step 3: Implement**: extract the custom-field filter of `entry_detail` into `fn custom_fields(e: &EntryRef<'_>) -> Vec<CustomField>`, use it in both.
- [ ] **Step 4: Run** `cargo test -p oxkey-core` → PASS; `make build` (Swift sees the new field).
- [ ] **Step 5: Commit** `feat(core): entry summaries say whether an entry has TOTP`.

---

### Task 3: Core: save/update decision (`check_login`, `save_login`)

**Files:**
- Modify: `core/src/model.rs`, `core/src/vault.rs` (two exported methods next to `entries_for_url`), `core/src/lib.rs` (re-exports)
- Test: `core/tests/autofill.rs`

**Interfaces:**
- Consumes: Task 1 `url_site`, `site_matches`, `Site::label`, `new_entry_url`, ranked `entries_for_url`.
- Produces (UniFFI):

```rust
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum LoginCheck {
    /// No entry for the site has this username: offer "Save login".
    New,
    /// An entry for the site has this username and password: nothing to ask.
    Unchanged { entry_id: String },
    /// Entries for the site with this username and another password, exact host first:
    /// offer "Update password?" (the user picks when there are several).
    Changed { candidates: Vec<EntrySummary> },
    /// The generated entry's password was submitted and no other entry fits: update it silently.
    Generated { entry_id: String },
    /// The generated entry's password was submitted where entries for this username already exist
    /// (change-password form): offer "Update the existing entry for <host>?".
    ReplacesExisting { generated_id: String, candidates: Vec<EntrySummary> },
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct LoginDraft {
    pub url: String,
    pub title: Option<String>,
    pub username: String,
    pub password: String,
    pub group_id: Option<String>,
    pub entry_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LoginSaved { Created { entry_id: String }, Updated { entry_id: String }, Unchanged { entry_id: String } }

pub fn check_login(&self, url: String, username: String, password: String, generated_id: Option<String>) -> Result<LoginCheck, VaultError>;
pub fn save_login(&self, login: LoginDraft) -> Result<LoginSaved, VaultError>;
```

`check_login` rules (pinned by the tests):
1. Not a web URL → `InvalidOperation`.
2. `site` = `entries_for_url(url)` without `generated_id`. Usernames compare trimmed and case-insensitively. `same_user` = entries of `site` with the submitted username; an empty submitted username makes `same_user` = all of `site` (password-only change forms).
3. `generated_id` given, the entry exists and its password equals the submitted one → `ReplacesExisting{candidates: same_user}` if `same_user` is non-empty, else `Generated{entry_id}`.
4. Else an entry of `same_user` with the same password → `Unchanged`; else `same_user` non-empty → `Changed`; else `New`.

`save_login` rules:
- `entry_id: Some`: the entry must exist outside the recycle bin (`NotFound`) and its URL must fit `url` (`site_matches`; else `InvalidOperation("entry belongs to another site")`). Sets the password and, when the submitted username is non-empty and differs, the username, through the existing `save_entry` path (history kept, `custom_fields`/`tags` `None`). Nothing differs → `Unchanged`: no history version, not dirty.
- `entry_id: None`: creates in `group_id` (default root) with title = non-empty `title` or `Site::label()`, URL = `new_entry_url(url)`.

- [ ] **Step 1: Write the failing tests** in `core/tests/autofill.rs` (add a helper `add_pw(v, title, user, pw, url)`):
  - `check_login_new_unchanged_changed`: entry `me`/`old` on `https://example.com` → `("me","old")` = `Unchanged{id}`; `("me","new")` = `Changed{[id]}`; `("you","x")` = `New`.
  - `check_login_ignores_username_case_and_spaces`: entry `me@example.com`/`pw` → `(" Me@Example.com ","pw")` = `Unchanged`.
  - `check_login_respects_ports`: entry `me` on `https://h.ts.net:5005` → check on `https://h.ts.net:4005` with `me` = `New`.
  - `check_login_ranks_exact_host_first`: `me` on `example.com` and on `login.example.com`; check on `https://login.example.com` with `("me","other")` → `Changed`, candidates `[login entry, parent entry]`.
  - `check_login_empty_username_offers_all_site_entries`: two entries on the site, `("","new")` → `Changed` with both.
  - `check_login_generated_entry`: generated G (`""`/`gen`) alone → `("me","gen",Some(G))` = `Generated{G}`; add `me`/`old` → same call = `ReplacesExisting{G,[existing]}`; `("me","typed",Some(G))` = `Changed{[existing]}`.
  - `check_login_rejects_non_web_urls`: `cmd://x` → `Err(InvalidOperation)`.
  - `save_login_creates_with_label_title_and_origin_url`: url `https://h.ts.net:5005/login?a=1`, no title/group/entry → `Created{id}`; title `h.ts.net:5005`, URL `https://h.ts.net:5005`, in root.
  - `save_login_updates_password_and_keeps_history`: `me`/`old` → save `new` with `entry_id` → `Updated`; `entry_history(id)` has one version with `old`; same call again → `Unchanged`, still one version.
  - `save_login_sets_username_of_generated_entry`: `""`/`gen` → save with username `me` → `Updated`, username `me`.
  - `save_login_refuses_other_site_and_recycled_entries`: entry on `example.com` with url `https://other.com` → `Err(InvalidOperation)`; after `delete_entry` → `Err(NotFound)`.
- [ ] **Step 2: Run** `cargo test -p oxkey-core --test autofill` → compile errors.
- [ ] **Step 3: Implement** types in `model.rs`, methods in `vault.rs` (doc comments state the rules), re-exports in `lib.rs`.
- [ ] **Step 4: Run** `cargo test -p oxkey-core` → PASS; `make build`.
- [ ] **Step 5: Commit** `feat(core): decide whether a submitted login is new, changed or unchanged` (body: rules in user terms; shared by the browser extension and a later server source).

---

### Task 4: App: frame codec and `oxkey-native-host`

**Files:**
- Create: `apps/macos/Shared/NativeFrame.swift`, `apps/macos/OxkeyNativeHost/main.swift`
- Modify: `apps/macos/project.yml` (new `tool` target embedded into `Oxkey.app/Contents/MacOS`; sources `OxkeyNativeHost` + `Shared/NativeFrame.swift`; hardened runtime; same team)
- Test: `apps/macos/OxkeyTests/NativeFrameTests.swift`

**Interfaces:**
- Produces (compiled into app and host):

```swift
enum NativeFrame {
    static let maxLength = 1 << 20
    enum Failure: Error { case tooLarge(Int) }
    static func encode(_ payload: Data) throws -> Data          // 4-byte LE length + payload
    static func next(from buffer: inout Data) throws -> Data?   // removes one complete frame, nil if incomplete
}
enum BridgePaths {
    /// ~/Library/Application Support/Oxkey/Browser/bridge.sock (directory 0700)
    static var socket: URL { get }
    static let hostName = "dev.oxkey.browser"
}
```

- Host behaviour: connect to `BridgePaths.socket`; on `ENOENT`/`ECONNREFUSED` run `/usr/bin/open -g -b dev.oxkey.Oxkey` once and retry every 200 ms for 10 s; still unreachable → write one frame `{"ok":false,"error":"app_unavailable"}` to stdout, exit 1. Connected → send the relay frame (Protocol), then copy frames stdin → socket and socket → stdout (two threads, `NativeFrame` on both sides, so an oversize frame ends the host instead of being forwarded). Exit 0 when either side closes. No JSON handling beyond the relay frame. Browser name: `proc_pidpath(getppid())`, walk up to the enclosing `.app`, its `CFBundleName`; fallback the executable name.

- [ ] **Step 1: Write failing tests** `NativeFrameTests`: round trip of `{"a":1}`; `next` on 1.5 frames returns the first and keeps the rest; on 3 bytes returns nil and leaves the buffer as is; `encode` of `maxLength + 1` bytes throws `tooLarge`; a header announcing `maxLength + 1` throws before the payload arrives; `BridgePaths.socket.path.utf8.count < 104` (sun_path limit).
- [ ] **Step 2: Run** `xcodebuild … test -only-testing:OxkeyTests/NativeFrameTests` (full command in `CLAUDE.md`) → compile failure.
- [ ] **Step 3: Implement** `NativeFrame.swift`, `main.swift`, the target (`type: tool`, `PRODUCT_NAME: oxkey-native-host`; in `Oxkey`'s `dependencies`: `- target: OxkeyNativeHost`, `embed: true`, `copy: {destination: executables}`).
- [ ] **Step 4: Run** tests → PASS; `make build`; `Oxkey.app/Contents/MacOS/oxkey-native-host` exists and `codesign -dv` shows the team.
- [ ] **Step 5: Manual check** with Oxkey not running: piping a frame into the host launches Oxkey; with no bridge yet it prints `app_unavailable` after 10 s and exits 1.
- [ ] **Step 6: Commit** `feat(macos): native messaging host that relays to the app`.

---

### Task 5: App: pairing store and challenge

**Files:**
- Create: `apps/macos/Oxkey/BrowserPairing.swift`
- Test: `apps/macos/OxkeyTests/BrowserPairingTests.swift`

**Interfaces:**
- Produces:

```swift
struct PairedBrowser: Identifiable, Equatable { let id: String; let browser: String; let paired: Date }
@MainActor final class BrowserPairing {
    init(service: String = "dev.oxkey.browser-pairing")              // tests pass a unique service
    func pair(browser: String) throws -> (id: String, secret: Data)  // 32 random bytes, data-protection keychain
    func verify(id: String, nonce: Data, mac: Data) -> Bool          // HMAC-SHA256(secret, nonce), CryptoKit constant-time compare
    func list() -> [PairedBrowser]                                   // newest first
    func remove(id: String)
}
```

Keychain: generic password, `kSecUseDataProtectionKeychain`, `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, account = pairing id (UUID), label = browser name, date = item creation date. Style of `Shared/TouchIDStore.swift`, without biometry.

- [ ] **Step 1: Write failing tests**: `testPairThenVerify` (HMAC computed in the test verifies; another nonce or a flipped byte fails); `testUnknownIdFails`; `testListAndRemove` (two pairings, newest first, with names; a removed one no longer verifies). `tearDown` removes the test service's items.
- [ ] **Step 2: Run** `-only-testing:OxkeyTests/BrowserPairingTests` → compile failure.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS (team-signed test host, as for the Touch ID tests).
- [ ] **Step 5: Commit** `feat(macos): store paired browsers with a shared secret`.

---

### Task 6: App: `BrowserBridge` request handlers

**Files:**
- Create: `apps/macos/Oxkey/BrowserBridge.swift`, `apps/macos/OxkeyTests/TestSupport.swift`, `apps/macos/OxkeyTests/BrowserBridgeTests.swift`
- Modify: `apps/macos/Oxkey/VaultSession.swift` (wrappers, interactive unlock), `apps/macos/Oxkey/QuickSearch.swift:74-88` (uses the shared unlock), `apps/macos/Oxkey/PasswordGeneratorView.swift` (settings type, optional `onUse`), `apps/macos/Oxkey/OxkeyApp.swift` (generator window), `apps/macos/OxkeyTests/VaultSessionTests.swift` (helpers moved out)

**Interfaces:**
- Consumes: Task 2 `hasTotp`; Task 3 `checkLogin`, `saveLogin`, `LoginCheck`, `LoginSaved`, `LoginDraft`; Task 5 `BrowserPairing`.
- Produces:

```swift
// VaultSession additions (empty / throwing when locked)
func entriesForURL(_ url: String) -> [EntrySummary]
func checkLogin(url: String, username: String, password: String, generatedId: String?) throws -> LoginCheck
func saveLogin(_ login: LoginDraft) throws -> LoginSaved          // through mutate {}
/// Touch ID if remembered, else brings up the main window. Shared by Quick Search and the bridge.
func unlockInteractively(openMainWindow: () -> Void) async

struct GeneratorSettings {
    enum Kind: String { case password, passphrase }
    static func load(_ defaults: UserDefaults) -> GeneratorSettings
    func generate(_ kind: Kind) throws -> String
}

@MainActor final class BrowserBridge {
    init(session: VaultSession, pairing: BrowserPairing,
         confirmPairing: @escaping (_ browser: String, _ code: String) async -> Bool,
         openMainWindow: @escaping () -> Void, openGenerator: @escaping () -> Void,
         defaults: UserDefaults = .standard)
    final class Connection { var browser = ""; var nonce: Data?; var pairingId: String? /* authenticated when set */ }
    func handle(_ request: Data, on connection: Connection) async -> Data   // one JSON request → one JSON response
    var statusEvent: Data { get }                                        // {"event":"status",...}
}
```

Handlers follow the Protocol table. Anything but `hello`/`auth`/`pair` without `pairingId` → `unpaired`. `hello` replaces the nonce, `auth` consumes it. `credentials`/`totp`/`copy` put the id at the front of `recent` (max 10, no duplicates; cleared when `session.state` leaves `.unlocked`). Ids created by `save_login` go into an in-memory set that `discard_entry` checks before `session.deleteEntry`; it is cleared together with `recent` when `session.state` leaves `.unlocked`, and never persisted or stored as a marker on the entry (a hijacked extension must not be able to delete older entries). `search` caps at 50. `generate`: `GeneratorSettings.load(defaults).generate(kind)`. JSON: one flat `Request: Decodable` with optional fields (`.convertFromSnakeCase`); responses encoded with `.convertToSnakeCase`.

- [ ] **Step 1: Move helpers** `tempCopy`, `testDefaults`, `unlocked` from `VaultSessionTests` into `TestSupport.swift` (`extension XCTestCase`). Whole `OxkeyTests` suite → PASS. Commit `chore(macos): share test helpers`.
- [ ] **Step 2: Write failing tests** in `BrowserBridgeTests` (bridge over `unlocked(tempCopy())`, `BrowserPairing` with a unique service, `confirmPairing` stub, JSON as dictionaries):
  - `testRequestsNeedAuth`: `entries_for_url` before auth → `unpaired`.
  - `testPairAuthAndReplay`: `pair` (stub yes) → secret; `hello` → nonce; `auth` with the right HMAC → ok, state `unlocked`; the same `auth` again → `unpaired`; stub no → `denied`.
  - `testEntriesForURLHasNoPasswords`: entries carry `has_totp`, no `password` key.
  - `testCredentialsEnforceSite`: entry on `https://example.com`; url `https://other.com` → `site_mismatch`; with `confirmed: true` → username/password; an entry without URL needs `confirmed`.
  - `testCredentialsForEntryInRecycleBinIsNotFound` (Review Focus 1).
  - `testTotpUsesSameSiteRule`, `testTotpWithoutSettingsIsNotFound`.
  - `testLockedReturnsLocked`: after `session.lock()` → `locked`; after unlocking again `recent` is empty.
  - `testSearchCapsResults` (Review Focus 4): 60 entries `a1…a60`, `search "a"` → 50, response smaller than `NativeFrame.maxLength`.
  - `testSaveLoginFlow`: `check_login` → `{"kind":"new"}`; `save_login` → `created`; `check_login` again → `{"kind":"unchanged","entry_id":…}`; `session.isDirty`.
  - `testDiscardOnlyOwnEntries`: created id → ok, entry in the recycle bin; fixture entry → `denied`; an id created before `session.lock()` and a new unlock → `denied`.
  - `testGenerateUsesAppSettings`: `generator.length` 12, `generator.symbols` false → 12 chars, no symbols; `generator.words` 4, separator `-` → passphrase of 4 words.
  - `testRecentListsFilledEntries`: `credentials` for A, then B → `recent` = [B, A].
- [ ] **Step 3: Run** `-only-testing:OxkeyTests/BrowserBridgeTests` → compile failure.
- [ ] **Step 4: Implement** the wrappers, `unlockInteractively` (moved from `QuickSearch.toggle()`, which then calls it), `GeneratorSettings` (keys and defaults of `PasswordGeneratorView`; the view keeps `@AppStorage`), `BrowserBridge`, and `Window("Password Generator", id: "generator")` with `PasswordGeneratorView(onUse: nil)` (no "Use Password" button then). `openGenerator` is wired in Task 7.
- [ ] **Step 5: Run** `make test` → PASS.
- [ ] **Step 6: Commit** `feat(macos): browser bridge request handlers`.

---

### Task 7: App: socket server, status events, Settings

**Files:**
- Create: `apps/macos/Oxkey/BrowserSocket.swift`, `apps/macos/Oxkey/BrowserIntegration.swift`
- Modify: `apps/macos/Oxkey/OxkeyApp.swift` (owns the bridge), `apps/macos/Oxkey/SettingsView.swift` (`Preferences.browserIntegration`, section), `apps/macos/Oxkey/BrowserBridge.swift` (status push)
- Test: `apps/macos/OxkeyTests/BrowserIntegrationTests.swift`, `apps/macos/OxkeyTests/BrowserSocketTests.swift`

**Interfaces:**
- Consumes: Task 4 `NativeFrame`, `BridgePaths`; Task 6 `BrowserBridge.handle`, `statusEvent`.
- Produces:

```swift
final class BrowserSocket {   // POSIX AF_UNIX listener + DispatchSource readers, off the main actor
    typealias ConnectionID = Int
    init(path: URL, onRelay: @escaping @Sendable (ConnectionID, Data) async -> Bool,   // false closes
         onRequest: @escaping @Sendable (ConnectionID, Data) async -> Data,
         onClose: @escaping @Sendable (ConnectionID) -> Void)
    func start() throws; func stop()
    func send(_ payload: Data, to: ConnectionID)
}
enum BrowserIntegration {
    static let chromiumExtensionID: String   // set in Task 8
    static let firefoxExtensionID = "browser@oxkey.dev"
    /// Writes dev.oxkey.browser.json into NativeMessagingHosts of every known browser whose data folder exists.
    static func install(hostPath: URL, home: URL = FileManager.default.homeDirectoryForCurrentUser) throws -> [URL]
    static func uninstall(home: URL = FileManager.default.homeDirectoryForCurrentUser)
}
```

Data folders under `~/Library/Application Support/`: `BraveSoftware/Brave-Browser`, `net.imput.helium`, `Chromium`, `Google/Chrome`, `Vivaldi`, `Arc/User Data`, `Microsoft Edge`, `Mozilla`. If a data folder exists, its `NativeMessagingHosts` subfolder is created when missing (no folder is created for browsers that are not installed). Chromium manifest: `{"name":"dev.oxkey.browser","description":"Oxkey","path":<absolute host path>,"type":"stdio","allowed_origins":["chrome-extension://<id>/"]}`; Mozilla: the same with `"allowed_extensions":["browser@oxkey.dev"]` instead.

Wiring: `Preferences.browserIntegration` (default off). On at launch or when toggled on: `install(hostPath: <bundle>/Contents/MacOS/oxkey-native-host)` (rewritten each launch, so a moved bundle heals), socket directory `0700`, stale socket file removed, socket started. Off: stop, `uninstall`. The bridge sends `statusEvent` to every authenticated connection whenever `session.state` changes (`withObservationTracking`, re-armed after each change). `confirmPairing` = app activated, `NSAlert` "Pair <browser>?", informative text "Continue only if <browser> shows the code <code>.", buttons "Pair" / "Don't Pair". Settings section "Browser": toggle "Browser integration", footer naming the supported browsers and that the extension is installed separately, list of `pairing.list()` with a Remove button each.

- [ ] **Step 1: Write failing tests**
  - `BrowserIntegrationTests` (temp `home`): only `BraveSoftware/Brave-Browser` and `Mozilla` exist → `install` writes exactly two files; Brave's JSON has `allowed_origins` with the Chromium ID and the given `path`; Mozilla's has `allowed_extensions`; no `Google/Chrome` folder appears; `uninstall` removes both files.
  - `BrowserSocketTests` (temp dir): a test client (`socket`/`connect`) sends the relay frame and one request; `onRequest` echoes → the client reads the echo; an oversize header closes the connection; `stop()` removes the socket file.
- [ ] **Step 2: Run** both classes → compile failure.
- [ ] **Step 3: Implement** both types, wiring, Settings section. A connection whose first frame is not a relay frame is closed.
- [ ] **Step 4: Run** `make test` → PASS; `make install`.
- [ ] **Step 5: Manual end-to-end** (Oxkey running, integration on): send `{"id":1,"type":"hello"}` through the real host with a short `node -e` script (length-prefixed frame on stdin) → `{"id":1,"ok":true,"result":{"nonce":…}}`; Brave's `NativeMessagingHosts/dev.oxkey.browser.json` shows the bundle path.
- [ ] **Step 6: Commit** `feat(macos): browser integration setting and bridge socket`.

---

### Task 8: Extension: scaffold, native client, pairing

**Files:**
- Create: `extension/package.json` (`"type":"module"`, `"scripts":{"test":"node --test test/"}`, devDependency `jsdom`), `extension/package-lock.json`, `extension/manifest.chromium.json`, `extension/manifest.firefox.json`, `extension/src/background.js`, `extension/src/native.js`, `extension/src/popup.html`, `extension/src/popup.js` (unstyled: status line and "Pair" only), `extension/test/native.test.js`
- Modify: `Makefile` (`extension` target; `test` runs `npm ci` when `extension/node_modules` is missing, then `npm test` in `extension/`), `.gitignore` (`extension/node_modules/`), `apps/macos/Oxkey/BrowserIntegration.swift` (real Chromium ID)

**Interfaces:**
- Produces (`extension/src/native.js`, ES module; takes a `connect()` returning a port-like `{postMessage, onMessage.addListener, onDisconnect.addListener, disconnect}`, so tests use a fake):

```js
export class OxkeyClient extends EventTarget {
  constructor({ connect, storage, timeoutMs = 15000 })  // storage: {get(key), set(obj), remove(key)} = storage.local
  async request(type, fields = {}, { timeoutMs } = {})   // connects + authenticates on first use; resolves `result` or throws OxkeyError
  async pair()                                           // dispatches 'paircode' (detail = 6 digits) at once, resolves when paired
  get status()                                           // {state: 'unknown'|'locked'|'unlocked'|'offline', database}
}                                                        // events: 'status', 'paircode'
export class OxkeyError extends Error { code }          // Protocol codes plus 'disconnected', 'timeout'
```

`request` runs `hello` + `auth` (HMAC via `crypto.subtle`, pairing `{pairing_id, secret}` in `storage.local` key `pairing`) once per connection; `unpaired` removes the stored pairing and rejects. `pair`/`unlock` use 120 s. On disconnect every pending request rejects with `disconnected` and the state becomes `offline`. Manifests: MV3, name "Oxkey", permissions `nativeMessaging`, `storage`, `scripting`, `alarms`, `tabs`; `host_permissions: ["<all_urls>"]`; `action.default_popup: "popup.html"`. Chromium: `background: {service_worker: "background.js", type: "module"}` and `key`. Firefox: `background: {scripts: ["background.js"], type: "module"}`, `browser_specific_settings.gecko: {id: "browser@oxkey.dev", strict_min_version: "128.0"}`. `make extension` copies `extension/src/` plus the matching manifest (as `manifest.json`) to `target/extension/{chromium,firefox}/` and zips Firefox to `target/extension/oxkey-firefox.zip`.

- [ ] **Step 1: Fixed Chromium ID.** `openssl genrsa 2048 | openssl rsa -pubout -outform DER | base64` → manifest `key`; ID = `printf %s "$KEY" | base64 -d | shasum -a 256 | head -c 32 | tr 0-9a-f a-p`. ID into `BrowserIntegration.chromiumExtensionID` and the README. The private key is not needed for unpacked loading; do not commit it.
- [ ] **Step 2: License check** of the dev dependencies: `cd extension && npm install --save-dev jsdom && npx --yes license-checker --summary` (one-off) → only MIT/ISC/BSD/Apache-2.0/0BSD/CC0. Anything else: stop and ask the user.
- [ ] **Step 3: Write failing tests** `test/native.test.js` (fake port, in-memory storage, fake app answering `hello`/`auth`/`pair`/`entries_for_url`):
  - `authenticates once per connection` (two requests → one hello/auth; the mac equals one computed with `node:crypto`).
  - `unpaired deletes the stored pairing`.
  - `pair emits the code and stores pairing_id and secret`.
  - `disconnect rejects pending requests` (Review Focus 2), state `offline`.
  - `locked status event clears entries` (Review Focus 2): a `status` event `locked` dispatches `status` with state `locked`.
  - `times out` (`timeoutMs: 10`, fake app silent) → `timeout`.
- [ ] **Step 4: Run** `cd extension && npm test` → FAIL (module missing).
- [ ] **Step 5: Implement** `native.js`; `background.js` (one `OxkeyClient` over `chrome.runtime.connectNative("dev.oxkey.browser")`; a router for `{to:'oxkey', type, …}` messages from extension pages only, checked via `sender.url` starting with `chrome.runtime.getURL('')`); the minimal popup.
- [ ] **Step 6: Run** `npm test` → PASS; `make extension`; load `target/extension/chromium` unpacked in Brave, open the popup, "Pair" → Oxkey asks "Pair Brave Browser?" with the popup's code → popup shows "Oxkey (Mac) · <database>". Same in Firefox via `about:debugging` → "Load Temporary Add-on".
- [ ] **Step 7: Commit** `feat(extension): connect to the Mac app and pair`.

---

### Task 9: Visual design with the user (gate)

**Files:**
- Create: `extension/src/ui/theme.css` (tokens: colours light/dark, type, radii, spacing, focus ring, motion), `extension/src/icons/` (toolbar icon 16/32/48/128 PNG, field icon SVG, light/dark)

- [ ] **Step 1:** Stop and work with the user, using `/impeccable`, `/hallmark` and `/ui-ux-pro-max`. Inputs: the three wireframes, the app icon (`apps/macos/Oxkey/AppIcon.icon/Assets/keyhole*.png`), "should feel like part of the Oxkey Mac app", keyboard-first (clear focus and selection states, `kbd` hints), legible on any page (the field icon sits inside foreign inputs), `prefers-color-scheme`, `prefers-reduced-motion`.
- [ ] **Step 2:** Show rendered samples of: field icon on light and dark inputs; dropdown (logins, codes with countdown, generator, locked, http warning); save card; popup. Iterate until the user approves.
- [ ] **Step 3:** Commit `feat(extension): visual design tokens and icons` with the approved files. Tasks 12–15 take colours, type and motion from `theme.css` only.

---

### Task 10: Extension: field detection

**Files:**
- Create: `extension/src/content/detect.js`, `extension/test/detect.test.js`, `extension/test/fixtures/*.html`, `extension/test/load.js` (loads classic content scripts into a jsdom window: `runScripts: "outside-only"`, `window.eval(source)`)

**Interfaces:**
- Produces (classic script, defines `globalThis.OxkeyDetect`; content scripts are classic scripts sharing one isolated world):

```js
OxkeyDetect.findFields(root /* Document | ShadowRoot */) →
  Array<{ el: HTMLInputElement, kind: 'username'|'password'|'new-password'|'otp', form: Element|null, group?: HTMLInputElement[] }>
OxkeyDetect.watch(document, onChange)   // MutationObserver incl. open shadow roots, debounced 100 ms
```

Starting heuristics (tune against the fixtures): `password` = visible `type=password` that is not `new-password`; `new-password` = `autocomplete="new-password"`, or the 2nd/3rd password field of a form, or a password field whose form/labels/name/id match `register|sign.?up|create|new|neu|confirm|bestätig|wiederhol|change|ändern`; `username` = `autocomplete=username|email`, else the last visible text/email input before the form's first password field; `otp` = `autocomplete="one-time-code"`, or name/id/placeholder/label matching `otp|totp|2fa|mfa|one.?time|verification|code|token|bestätigungscode` with `inputmode=numeric` or `maxlength` 4–8; split OTP = 4–8 adjacent visible `maxlength=1` inputs in one container → one `otp` field with `group`. Excluded: hidden, disabled, readonly or zero-size inputs; `autocomplete` `cc-*`, `postal-code`, `tel*`; names/ids matching `zip|postal|plz|card|cvc|cvv|iban|phone|telefon|captcha|search|suche`; inputs under `aria-hidden="true"`.

- [ ] **Step 1: Write fixtures and failing tests**: `login-basic.html` (email + password → username, password), `login-two-step.html` (username only, `autocomplete=username`), `signup.html` (email, password, confirm → username, new-password ×2), `change-password.html` (current, new, confirm → password, new-password ×2), `otp-single.html`, `otp-split.html` (6 boxes → one `otp`, `group.length === 6`), `shadow.html` (login inside an open shadow root), `exclusions.html` (zip, card number, CVC, phone, captcha, search → nothing), `hidden.html` (hidden password → nothing).
- [ ] **Step 2: Run** `npm test` → FAIL. **Step 3: Implement** `detect.js`. **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(extension): detect login, new-password and one-time-code fields`.

---

### Task 11: Extension: fill routine

**Files:**
- Create: `extension/src/content/fill.js`, `extension/test/fill.test.js`

**Interfaces:**
- Produces (`globalThis.OxkeyFill`):

```js
OxkeyFill.setValue(input, value)                       // native HTMLInputElement value setter, then input + change (bubbles, composed)
OxkeyFill.fillLogin(fields, focused, { username, password })   // username + password of the focused field's form
OxkeyFill.fillCode(field, code)                        // single input, or one character per box of field.group
OxkeyFill.fillNewPassword(fields, form, password)      // every new-password field of form
```

- [ ] **Step 1: Write failing tests**: `setValue` fires `input` and `change` with `bubbles` and `composed`; an instance-level `value` setter that ignores writes (React-style) still gets the value via the prototype setter; `fillLogin` on `login-basic.html` fills both, on `signup.html` leaves new-password fields alone; `fillCode` puts `"123456"` one digit per box and the whole code into a single field; `fillNewPassword` fills both fields of `signup.html`; nothing outside the given form changes.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** `feat(extension): fill values the way frameworks notice`.

---

### Task 12: Extension: field icon and dropdown (logins and codes)

**Files:**
- Create: `extension/src/content/inline.js` (icon, dropdown host, focus), `extension/src/ui/dropdown.html`, `extension/src/ui/dropdown.js`, `extension/src/ui/common.js` (list rendering and keyboard navigation, shared with the popup), `extension/test/inline.test.js`
- Modify: both manifests (`content_scripts`: `detect.js`, `fill.js`, `inline.js`, `all_frames: true`, `run_at: "document_idle"`; `web_accessible_resources` for `ui/*` with `use_dynamic_url: true` on Chromium; `commands.open-dropdown`), `extension/src/background.js`

**Behaviour (goals 1, 2, 6; decisions on plain http and connection lifecycle; clickjacking defences):**
- Icon: host element with a closed shadow root at the right edge of each detected username/password/otp field, kept in place on resize/scroll; reacts to `isTrusted` clicks only; draws without contacting the app.
- Open (icon click, or the `open-dropdown` command while such a field has focus): the content script makes a random token, sends `{type:'dropdown-open', token, kind}`; the background records `{tab, frameId, url: sender.url}` for the token (memory and `storage.session`). The content script shows the iframe `ui/dropdown.html#<token>` directly below the field inside a `popover="manual"` host (top layer) and focuses it. The dropdown asks the background for its rows by token: `entries_for_url(recorded url)`; for `otp` only `has_totp` entries, the tab's last filled entry first, each with `totp`.
- Keys in the dropdown: Up/Down select, Enter fills, Esc closes and returns focus to the field. No filter typing. Rows: title and username; for codes, the code and seconds left, refreshed every second.
- Fill: dropdown → background `{type:'fill', token, entry_id}` → `credentials`/`totp` with the recorded URL → `tabs.sendMessage(tab, {type:'fill', …}, {frameId})` → `OxkeyFill`. Background stores `lastFilled[tab] = entry_id` in `storage.session`.
- States: app not running → "Oxkey is not running" (the request starts it via the host, then the list loads); `locked` → "Oxkey is locked" plus an `unlock` request, list loads on the unlocked `status` event; none → "No logins for <site>"; `http:` page → warning line above the list.
- Clickjacking: pointer input in the dropdown acts only if `isTrusted` and after the content script confirmed (asked through the background by token) that the host is topmost at the click point (`elementsFromPoint`) and the computed opacity of host, `html` and `body` is 1. A `MutationObserver` on `html`/`body` `style`/`class` and on the host closes the dropdown on change. The keyboard path needs no check.
- Shortcuts: pick defaults for `open-dropdown` and `_execute_action` that are free in Brave, Helium, ungoogled-Chromium and Firefox on macOS (check each browser's built-in list); write the choice and how to remap into the README.

- [ ] **Step 1: Write failing tests** (`inline.test.js`): icon hosts attach for username/password/otp fields and not for excluded inputs; an untrusted click on the icon does not open; the background's close message returns focus to the field.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** with `theme.css`. **Step 4: Run** `npm test` → PASS.
- [ ] **Step 5: Manual check, keyboard only**, Brave and Firefox: login page (Tab to username, shortcut, Down, Enter → both filled); 2FA page right after (shortcut, Enter → code); `host:5005` and `host:4005` with one entry each (only the matching one offered); `http://` page (warning); lock Oxkey with the dropdown open (rows disappear, "locked" shown).
- [ ] **Step 6: Commit** `feat(extension): fill logins and one-time codes from a dropdown under the field`.

---

### Task 13: Extension: generate on new-password fields

**Files:**
- Modify: `extension/src/content/inline.js`, `extension/src/ui/dropdown.js`, `extension/src/background.js`

**Behaviour (goal 4; decisions "generated entry, then submit", "app locked while generating", "Options…"):**
- On `new-password` fields the dropdown shows "Use strong password" and "Use passphrase" (each with a preview from `generate`) and "Options…" (`open_generator`).
- Enter on a generated row: the background calls `save_login({url: recorded url, username: value of the form's username field or "", password})`, stores `generated[tab] = {entry_id, url}` in `storage.session`, then fills every `new-password` field of that form. The password is not kept after the fill.
- Locked: "Oxkey is locked", `unlock`, previews and fill continue after the unlocked `status` event.

- [ ] **Step 1: Implement.**
- [ ] **Step 2:** `npm test` → PASS. Manual check in Brave and Firefox: signup page → shortcut on the password field → "Use strong password" → Enter → both fields filled, entry in Oxkey titled with the site label, URL = origin with port; "Use passphrase" follows the app's word settings; "Options…" opens the app's generator window; with Oxkey locked the fill happens after Touch ID.
- [ ] **Step 3: Commit** `feat(extension): generate a password and save the entry at once`.

---

### Task 14: Extension: submit detection, save card, pending logins

**Files:**
- Create: `extension/src/content/submit.js`, `extension/src/ui/card.html`, `extension/src/ui/card.js`, `extension/test/submit.test.js`
- Modify: manifests (`submit.js` in `content_scripts`), `extension/src/background.js`, `extension/src/content/inline.js` (card host in the top frame)

**Interfaces:**
- `globalThis.OxkeySubmit.watch(document, onSubmit)`; `onSubmit({ username, password })` fires once per submit-like action: form `submit`, click on a submit button (`button` without `type`, `[type=submit]`, `[role=button]`) inside a form with a filled password field, Enter in such a form. `password` = the new-password value if the form has one, else the password field's. Empty password → nothing.
- Pending logins: `storage.session` key `pending` = `[{id, tab, url, username, password, created, generatedId?}]`, dropped after 30 minutes (checked on every read and by an `alarms` alarm every 5 minutes); toolbar badge = count.

**Behaviour (goal 3; decisions "pending save", "connection lifecycle", "submit while locked", "generate on a change-password form", "ambiguous update target"):**
- Content script sends `{type:'submitted', username, password}`; the background takes the URL from `sender.url`, ignores "never here" sites (`storage.local` `neverHere`; site key = `new URL(url).host` without a leading `www.`), then:
  - native client connected and unlocked → `check_login(url, username, password, generated[tab]?.entry_id)`: `unchanged` → nothing; `generated` → `save_login({…, entry_id})` silently; `new`/`changed`/`replaces_existing` → store pending, show the card in the tab's top frame;
  - otherwise → store pending only (badge). No card, no connection attempt.
- Card (top right, takes focus): `new` → "Save login for <site>?" with group picker (`groups`, default root); `changed` → "Update password?" with a candidate picker when > 1; `replaces_existing` → "Update the existing entry for <site>?" (yes: `save_login` into the chosen candidate, then `discard_entry(generatedId)`; `denied` there, because the app locked in between, leaves the generated entry and shows no error; no: both stay). Enter = primary, Esc = hide (stays pending, reachable in the popup), "Never here" stores the site and drops the pending login. After a navigation the top-frame content script asks for its tab's pending card and shows it again until decided or expired.

- [ ] **Step 1: Write failing tests** (`submit.test.js`): `submit` on `login-basic.html` reports username and password; a click on the submit button followed by the `submit` event reports once; `change-password.html` reports the new password; an empty password reports nothing; a search form reports nothing.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** `npm test` → PASS.
- [ ] **Step 5: Manual check**: new login → card → Enter → entry created; same login again → no card; changed password → "Update password?" → old password in the entry history; submit with Oxkey locked → no card, badge 1; generate on a change-password form and submit → "Update the existing entry" → yes → existing entry updated, generated one in the recycle bin.
- [ ] **Step 6: Commit** `feat(extension): offer to save or update a login after submit`.

---

### Task 15: Extension: toolbar popup

**Files:**
- Modify: `extension/src/popup.html`, `extension/src/popup.js`, `extension/src/background.js`
- Uses: `extension/src/ui/common.js`, `theme.css`

**Behaviour (goal 5; decisions "popup fill for a different domain", "pending save"):**
- Opens with focus in the search field. Empty query: "This site" (`entries_for_url` of the active tab), then "Recent" (`recent`), then "Pending logins". Typing: `search`, debounced 150 ms. Up/Down select; Enter fills into the active tab's top frame. If the entry is not among the tab's `entries_for_url` or has no URL, an inline confirm "Belongs to <entry site>, fill on <tab site> anyway?" takes Enter/Esc; Enter sends `credentials` with `confirmed: true` (the background accepts `confirmed` only from the popup page). Cmd+B / Cmd+C / Cmd+T → `copy` username / password / totp, with a short "Copied" line.
- "+" (and Cmd+N): "New entry" form; title and URL from the tab (`new URL(url).host` without `www.` and `.origin`, so the port stays), password from `generate` with re-roll (Cmd+R), username, group (`groups`, default root); Cmd+Enter → `save_login` with `title`.
- Pending logins: Enter on one → `unlock` if needed → `check_login` → the card's choices, inline.
- Re-check pending logins whenever the client turns `unlocked` (no connection started for it): drop `unchanged`, save `generated` silently, keep the rest with their check; show the card when one belongs to the active tab. Reason: a submit before the first user action of a browser session is parked unchecked, so the badge counted unchanged logins (user report after Task 14).
- Status line: "Oxkey (Mac) · <database>" and the lock state; "Pair" while unpaired; "Oxkey is not running" on `app_unavailable`. A `locked` status event clears all lists at once.

- [ ] **Step 1: Implement.**
- [ ] **Step 2:** `npm test` → PASS. Manual check in Brave and Firefox: shortcut opens the popup with focus in search; this-site entries first; search finds other sites; filling one of those asks "fill anyway?"; Cmd+B/C/T copy (Oxkey clears after 30 s); new entry keeps the port in title and URL; a pending login from a locked submit can be saved after Touch ID; locking Oxkey clears the open popup. If a browser swallows Cmd+T or Cmd+N in popups, report it to the user instead of picking another key.
- [ ] **Step 3: Commit** `feat(extension): toolbar popup with search, copy and new entry`.

---

### Task 16: Firefox signing, four-browser check, docs

**Files:**
- Modify: `README.md` (Features: browser extension; setup: enable "Browser integration", load unpacked in Brave/Helium/ungoogled-Chromium with developer mode, Firefox `.xpi`; shortcuts and remapping; Firefox MV3: grant "Access your data for all websites" in the add-on's permissions), `docs/ROADMAP.md` (tick "Browser extension via the Mac app"), `CLAUDE.md` (architecture: `extension/`, `BrowserBridge`, host; commands: `make extension`, `cd extension && npm test`)

- [ ] **Step 1: Firefox signing (unlisted)** via the AMO Developer Hub web form ("On your own"): upload `target/extension/oxkey-firefox.zip`, download the signed `.xpi`, install, grant the all-sites permission. (No `web-ext`: MPL.)
- [ ] **Step 2: Manual check, keyboard only,** in Brave, Helium, ungoogled-Chromium and Firefox on a few real login, signup and 2FA pages plus both ts.net ports: fill, code, generate, save/update card, popup. Results go into the commit body.
- [ ] **Step 3:** `make test` and `make build` → PASS; `graphify update .`.
- [ ] **Step 4: Commit** `docs: browser extension setup and features`. Ask the user before `git merge --ff-only` into `main` and before any push.
