# Roadmap

MVP (in progress): open, browse, edit, save KDBX on macOS. See `docs/specs/2026-10-20-weakbox-mvp.md`.

All items below are committed follow-ups, roughly in order.

## Mac app

- [x] Search (title, username, URL, notes, tags)
- [x] Quick Search window (global shortcut)
- [x] Configurable Quick Search shortcut
- [x] Password generator (character sets + diceware)
- [x] TOTP display and copy (KeePassXC `otp`, KeePass `TimeOtp-*`, legacy `TOTP Seed`)
- [x] Custom field editing (add, rename, remove, protect)
- [x] TOTP setup in the editor (secret key, otpauth URI, QR code from a pasted screenshot or image file)
- [x] Steam codes
- [x] Touch ID unlock (master password in the data protection keychain, `.biometryCurrentSet`)
- [x] Remember the last opened database and offer Touch ID right at launch
- [x] Recycle bin (KeePass-compatible) instead of hard delete
- [x] Attachments: view (Quick Look), add, export, remove
- [x] Entry history: view and restore
- [x] Create new database (KDBX 4, Argon2id, sane defaults)
- [x] Import from CSV into a new group of the open database: Chrome, Edge, Firefox, Safari,
  Bitwarden, 1Password and KeePassXC CSV or any CSV with a header row. Parsing lives in the core,
  so Android reuses it; columns are reviewed and mapped before anything is written
- [x] Import Bitwarden JSON (unencrypted): logins, notes, cards, identities, SSH keys, custom fields
- [x] Import KeePass 2 XML (KeePass, KeePassXC); attachments and history are reported, not imported
- [x] Import 1Password 1PUX (same flow as CSV)
- [x] Auto-lock on idle / sleep / screen lock
- [x] Auto-save after every edit (core saves a snapshot, so edits continue during the KDF)
- [x] Tags, custom icons, favicons
- [x] Merge on external change (instead of refusing save); refuses when attachments do not line up
  (keepass crate limitation) and keeps this database's settings over the other file's
- [x] macOS Password AutoFill extension (ASCredentialProviderViewController): URL matching in the
  core, encrypted copy shared through the app group, Touch ID or password on every request.
  Opt-in build (`OXKEY_AUTOFILL=1`) until there is a paid Developer Program team
- [ ] AutoFill: key file databases, one-time codes (macOS 15 `prepareOneTimeCodeCredentialList`)
- [ ] Passkeys
- [ ] YubiKey challenge-response
- [ ] SSH agent (KeeAgent-compatible)
- [ ] Database audit (weak, reused, HIBP k-anonymity)
- [ ] Signing, notarization, Sparkle or App Store distribution
- [ ] CI: `cargo test`, `swift test`, app build on GitHub Actions

## Browser

- [ ] KeePassXC-Browser native-messaging protocol in the Mac app (reuse existing extension)
- [ ] Own browser extension (only if KeePassXC-Browser is not enough)

## Self-hosted sync server + browser extension

Goal: a small Docker service on the user's own server. The browser extension (and later every
client) can load and save the vault there, or work against a local database as Strongbox does.
Zero-knowledge: the server only stores the encrypted `.kdbx`. Decryption only happens in clients.

- [ ] **Core as bytes API** (planned in MVP Task 3): `Vault::open_bytes` / `Vault::to_bytes`, so
  clients without a file path (WASM, Android `content://`, server sync) use the same core.
  `mark_saved` needs a generation token (race between `to_bytes`, a new edit and `mark_saved`)
  before WASM/Android rely on it
- [ ] **Core for WASM:** build `core` for `wasm32-unknown-unknown` with `wasm-bindgen`
  (`getrandom` needs its WASM feature; file I/O behind `cfg`). Check early that it compiles.
  Argon2 is slower in WASM but usable.
- [ ] **Server (`server/`, Rust + `axum`, Docker image):**
  - Stores encrypted `.kdbx` blobs only, never keys or plaintext
  - `GET /api/vaults/{id}` returns the bytes plus `ETag`
  - `PUT /api/vaults/{id}` with `If-Match`; on a stale ETag it returns `412 Precondition Failed`
    (same idea as `ChangedOnDisk` in the core)
  - Auth: per-device API tokens. HTTPS only, behind a reverse proxy such as Caddy or Traefik
  - Volume for data, a backup of old versions (keep the last N), `docker compose` example
- [ ] **Browser extension (WebExtension, Chrome + Firefox) with WASM core.** Vault source is one of:
  - **Server:** fetch the `.kdbx` from the API and unlock locally. Works without the desktop app
  - **Local via desktop app:** native messaging to the Oxkey Mac app (the Strongbox way;
    KeePassXC-Browser protocol, see Browser section)
  - **Local file:** File System Access API (Chromium only; Firefox has no persistent file handles)
- [ ] Mac and Android apps can use the server as a sync source (same API)
- [ ] Merge on conflict becomes important here (many devices write the same file); see Mac app list

Security notes:
- On untrusted devices, typing the master password risks keyloggers. Mitigations: a separate
  smaller `.kdbx` for travel, read-only mode, short auto-lock, YubiKey or key file as second factor.
- A web app served by the server can be swapped for malicious JavaScript if the server is
  compromised. An installed extension is safer because its code is fixed at install time.
  So: extension first, a hosted web vault only later and optional.

## Android

- [ ] Build `core` for Android with `cargo-ndk` (arm64-v8a, armeabi-v7a, x86_64)
- [ ] UniFFI Kotlin bindings, packaged as AAR
- [ ] Jetpack Compose app: unlock, browse, edit, save (via Storage Access Framework)
- [ ] Android Autofill service, biometric unlock

## Open points

- [ ] **App Sandbox:** MVP runs without sandbox, because atomic save writes a temp file next to the
  database and the sandbox only grants access to the selected file. Needed for Mac App Store. Options:
  security-scoped bookmark on the parent folder, or `NSFileCoordinator` + `replaceItemAt` with a temp
  file in the app container. Decide before first public release. The remembered last database is
  a plain path today; with the sandbox it needs a security-scoped bookmark.
- [ ] History limits: the `keepass` crate ignores `HistoryMaxItems` / `HistoryMaxSize` from the
  database metadata, so history grows without bound. Enforce both in the core on save.
- [ ] Save a copy… escape hatch for ChangedOnDisk and missing/moved files (before daily use)
- [ ] Third-party license notices (MIT notices, MPL-2.0 source pointer for UniFFI) before distribution

## Later / maybe

- [ ] iOS app (SwiftUI, same Swift package)
- [ ] Cloud storage providers (WebDAV, SFTP) — iCloud Drive/Dropbox work via file system first
