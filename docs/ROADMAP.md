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
- [x] Import Psono CSV (header recognized, columns mapped per item type)
- [x] Auto-lock on idle / sleep / screen lock
- [x] Auto-save after every edit (core saves a snapshot, so edits continue during the KDF)
- [x] Tags, custom icons, favicons
- [x] Redesign: Touch ID first unlock screen, All Entries with counts, coloured group symbols,
  website icons for all entries (offered after import)
- [x] Group chip on each entry in the desktop app's All Entries and search results; group picker in
  the New Entry editor (desktop and Mac)
- [x] Merge on external change (instead of refusing save); refuses when attachments do not line up
  (keepass crate limitation) and keeps this database's settings over the other file's
- [x] macOS Password AutoFill extension (ASCredentialProviderViewController): URL matching in the
  core, encrypted copy shared through the app group, Touch ID or password on every request.
  Opt-in build (`OXKEY_AUTOFILL=1`) until there is a paid Developer Program team
- [x] Passkeys: store and view (KeePassXC `KPEX_PASSKEY_*` fields, Bitwarden JSON import), private key
  only after Touch ID
- [ ] Passkeys: sign in and create through the AutoFill extension (needs a paid team), export via
  Credential Exchange (macOS 26)
- [x] Key files: create one (KeePass XML v2.0, never overwrites a file) when making a database or in
  File > Change Master Key…, which sets password and key file of an open database and saves at once
- [ ] YubiKey challenge-response
- [x] SSH agent (KeeAgent-compatible): keys from entries with a `KeeAgent.settings` attachment and an OpenSSH
  key attachment (Ed25519, ECDSA P-256, RSA; encrypted keys open with the entry password), socket
  `~/.ssh/oxkey-agent.sock` while unlocked, Touch ID for keys with the confirm constraint. Add a key
  from File > SSH Keys… or an entry's Attachments area, which lists, switches and removes keys. "Add to ~/.ssh/config…" backs up and edits the config after asking. Not yet: PEM-format
  keys, loading keys into another agent
- [x] Database audit (weak, reused, HIBP k-anonymity)
- [x] Unlock animation: a short transition from the unlock screen into the vault instead of a hard cut
- [x] Ask for the master password again from time to time even with Touch ID (e.g. every 7 days,
  configurable), so the user does not forget it; Touch ID works again after a correct entry
- [ ] Signing, notarization, Sparkle or App Store distribution
- [x] CI: `cargo test` on Linux, `make test` on macOS (extension, core, Swift package, app; ad-hoc
  signed, so the keychain-bound browser pairing and bridge tests are skipped) on GitHub Actions

## Desktop (Windows, then Linux)

Spec: `docs/specs/2026-10-31-desktop-port.md`. Tauri 2 app in `apps/desktop/` linking the core
directly; no biometrics in the first version.

- [x] Core tests run on Windows in CI
- [x] Atomic save survives a briefly locked file on Windows (retry + test)
- [x] `apps/desktop` workspace member, session state machine, commands (unlock, browse, search, edit, auto-save)
- [x] Windows UI: unlock, tree, entry detail, editor, unsaved prompt
- [x] Platform seam: sensitive clipboard, idle lock, session lock and sleep lock, capture exclusion
- [x] Quick search shortcut (Ctrl+Shift+Space)
- [x] Browser extension bridge (named pipe, host registration, pairing; untested on real Windows)
- [x] Import, audit, installer (NSIS, per user, bundles `oxkey-native-host.exe`; unsigned, untested on real Windows)
- [x] Linux build (`.deb`/`.rpm`, pairing secrets in Secret Service, browser manifests per browser; built in CI, untested on a real Linux desktop; no global shortcut or idle lock on Wayland)
- [x] Desktop sidebar: automatic Passkeys and SSH Keys sections next to All Entries (shown when the database has any; `EntrySummary.has_passkey`/`has_ssh_key`). The Mac sidebar has them too

## Browser

Decision (2026-10-23): Oxkey's own browser extension. The first version gets its data from the
running Mac app over native messaging (`docs/specs/2026-10-23-browser-extension.md`); the WASM
core with a server source stays the later item in "Self-hosted sync server + browser extension".
KeePassXC-Browser would need the Mac app running and cannot reach a remote vault.

- [x] Browser extension via the Mac app (native messaging, MV3) for Brave, Helium,
  ungoogled-Chromium and Firefox: keyboard-first dropdown under login and one-time-code fields,
  save/update card, generator that saves the entry at once, toolbar popup with search and new
  entry. Ports are part of the site (core matching, also for macOS AutoFill). Personal
  distribution (unpacked, Firefox unlisted). Plan: `docs/superpowers/plans/2026-10-24-browser-extension.md`
- [x] Passkeys in the browser extension: sign in (`navigator.credentials.get` hook in the page,
  signing in the core, Touch ID per sign-in; no paid team needed)
- [x] Passkeys in the browser extension: create (`navigator.credentials.create`, ES256, no
  attestation, new entry in the root group)
- [x] Passkeys in the browser extension: a picker (card in the page) for several passkeys of one site
- [x] Browser extension: visual feedback and motion (field icon states, dropdown open/close, fill
  confirmation, locked/unlocked and error states, save-login prompt, toolbar popup); respect
  `prefers-reduced-motion`
- [x] Browser extension: new password on pages whose signup form is not recognised (dice button in the
  popup, right click on the toolbar icon, both turn the page's password fields into new-password
  fields and open the generator, or on a page without one a new entry with a generated password); orange border on dropdown, save card and popup
- [x] Browser extension polish: filterable group tree instead of a select (save card and popup),
  entry choice as a list with "New entry", fewer buttons on the save card, one-letter tiles, marked
  pending logins, shorter key hints
- [x] Browser extension: a login already stored for another site can add the new URL to that entry
- [x] Browser extension: discard a pending login from the popup
- [ ] Later: own browser extension with WASM core and server source: see "Self-hosted sync server
  + browser extension"
- [ ] Maybe later: KeePassXC-Browser native-messaging protocol in the Mac app (reuse the existing
  extension). Its protocol docs live in a GPL repository; check the clean-room rule first

## Self-hosted sync server + browser extension

Goal: a small Docker service on the user's own server, similar to Psono: remote access to the
vaults from the browser extension (and later every client), for several users who can share
vaults. Clients can also work against a local database as Strongbox does. Zero-knowledge: the
server only stores encrypted `.kdbx` files and wrapped keys. Decryption only happens in clients.

- [x] **Core as bytes API**: `Vault::open_bytes` / `Vault::export_bytes` (bytes plus edit generation),
  so clients without a file path (WASM, Android `content://`, server sync) use the same core.
  `mark_saved(generation)` keeps `dirty` when an edit happened after the export.
  `Vault::create_bytes` makes a new database in memory (on wasm32 the KDF uses the minimum
  iterations, because `Instant::now()` panics there)
- [ ] **Core for WASM:** build `core` for `wasm32-unknown-unknown` with `wasm-bindgen`
  (`getrandom` needs its WASM feature; file I/O behind `cfg`). Check early that it compiles.
  Argon2 is slower in WASM but usable.
  Spike result: compiles for `wasm32-unknown-unknown` (crate `core-wasm`, `make wasm`), 11 Node tests
  (open KDBX 3/4, errors, URL matching, TOTP); open about 0.6 s at 64 MiB Argon2id. Edit/save paths,
  `Instant`/chrono `now()` and a browser run are still untested.
- [ ] **Server (`server/`, Rust + `axum`, Docker image):**
  - Stores encrypted `.kdbx` blobs only, never keys or plaintext
  - `GET /api/vaults/{id}` returns the bytes plus `ETag`
  - `PUT /api/vaults/{id}` with `If-Match`; on a stale ETag it returns `412 Precondition Failed`
    (same idea as `ChangedOnDisk` in the core)
  - Auth: user accounts (see Multi-user below) with per-device API tokens. HTTPS only, behind a
    reverse proxy such as Caddy or Traefik
  - Volume for data, a backup of old versions (keep the last N), `docker compose` example
- [ ] **Browser extension (WebExtension, Chrome + Firefox) with WASM core.** Vault source is one of:
  - **Server:** fetch the `.kdbx` from the API and unlock locally. Works without the desktop app
  - **Local via desktop app:** native messaging to the Oxkey Mac app (first version, see
    "Browser"); the server/WASM source answers the same request protocol
  - **Local file:** File System Access API (Chromium only; Firefox has no persistent file handles)
- [ ] **Multi-user:** several users on one server, each with their own vaults, plus shared vaults
  (family, team). Unit of sharing is a whole vault (one `.kdbx`), not single entries as in Psono:
  it fits KDBX and keeps every vault readable by KeePass. Planned shape:
  - Server: user accounts (login with a server password and TOTP 2FA), devices/tokens per user,
    an admin who invites users, per-vault members with a role (read or read/write)
  - Keys: every user has an X25519 key pair; the private key is encrypted with a key derived from
    the user's password and only unwrapped in clients. A shared vault is opened with a random
    vault secret (used as the KDBX key file), wrapped for each member's public key. The server
    stores the wrapped secrets and never sees one in the clear
  - Removing a member rotates the vault secret (re-encrypt the `.kdbx`, wrap for the others)
  - Read-only members: the server refuses their `PUT`
  - Open: personal vaults keep a KeePass master password (portable) or also use a wrapped secret
- [ ] Mac and Android apps can use the server as a sync source (same API)
- [ ] Merge on conflict becomes important here (many devices write the same file); see Mac app list

Security notes:
- On untrusted devices, typing the master password risks keyloggers. Mitigations: a separate
  smaller `.kdbx` for travel, read-only mode, short auto-lock, YubiKey or key file as second factor.
- A web app served by the server can be swapped for malicious JavaScript if the server is
  compromised. An installed extension is safer because its code is fixed at install time.
  So: extension first, a hosted web vault only later and optional.

## Android

- [x] Build `core` for Android with `cargo-ndk` (arm64-v8a, armeabi-v7a, x86_64): `scripts/build-android-core.sh`, `make android`
- [x] UniFFI Kotlin bindings (generated into the app module; an AAR only once a second consumer needs one)
- [x] Jetpack Compose app: unlock, browse, search, entry details, copy and TOTP, auto-lock, edit, create and delete
  entries with autosave (`apps/android`). Saves guard the picked file: hash check, private backup, read-back
- [x] Android: groups (create, rename, delete) and the password and passphrase generator in the entry editor
- [x] Android: custom fields in the editor (add, remove, protect) and the entry history (view and restore a version)
- [x] Android: group icons as on the Mac. A group shows the icon stored in the file (built-in or custom image; the default folder keeps the symbol guessed from the name) and "Change icon" on its page picks one of KeePass' 69 built-in icons (`Vault::set_group_icon`, Material icons for the set in `BuiltinIcons.kt`). Not planned: custom images for groups (the Mac does not offer them either), entry icons from the built-in set
- [x] Android: move a group into another group (`Vault::move_to_group`, which the core already had; button on the group's page)
- [x] Android: attachments: save into a picked file, add (up to 32 MB) and remove, history kept. Not planned: opening in another app, which would leave a plaintext copy in the cache
- [x] Android: merge when the file changed elsewhere (`Vault::merge_bytes`; a file that cannot be merged safely still refuses with "The file changed outside Oxkey")
- [x] Android biometric unlock (fingerprint via Keystore key, databases without a key file)
- [x] Android Autofill service: web logins in trusted browsers (`docs/superpowers/plans/2026-11-09-android-autofill.md`)
- [x] Android Autofill for native apps: entries whose URL is `androidapp://<package>` (`Vault::entries_for_android_app`, exact package)
- [x] Android Autofill for key file databases (the key file is read from its remembered URI, never copied)
- [x] Android Autofill: inline suggestions (keyboard chip, API 30+, `androidx.autofill`, Apache-2.0)
- [x] Android Autofill: link native apps to web URLs. A native app also gets the entries of the sites it has verified App Links for (`DomainVerificationManager`, Android 12+, read locally, no network; `verifiedHosts`). The other way round (an `androidapp://` entry in a browser) is not planned: it would need the package list or the network
- [x] Several URLs per entry, step 1 (core only): the core matches every address of an entry (`URL`, then `KP2A_URL`, `KP2A_URL_<n>`, as Keepass2Android and KeePassXC's additional URLs) for sites, apps, AutoFill identities, saving a login and search. No record changes; link an app by adding the custom field `KP2A_URL_1` = `androidapp://<package>`. Plan: `docs/superpowers/plans/2026-11-12-multiple-urls.md`
- [ ] Several URLs per entry, step 2 (Mac editor and entry page done: **Add URL** rows under URL): done on Android and in the core (`EntryDetail.extra_urls`, `EntryDraft.extra_urls`: the editor adds websites and picks installed apps, the entry page shows apps by name; the additional-URL fields stay in `custom_fields`, so Mac and desktop lose nothing). Open: `Vault::add_url` with "Remember this app for this entry" (off by default, apps only) when filling from "Other logins", the "Other logins" search over extra URLs, and address rows in the Mac and desktop editors
- [x] Android Autofill: pick any entry, not only the ones matching the app or site (the sheet always lists the database: matches on top, "Other logins" below, with search; no silent fill; `save_only` still offers nothing)
- [x] Android Autofill: save new logins (`onSaveRequest` opens a sheet; `check_login`/`save_login` also take `androidapp://<package>`)
- [x] Windows and Linux: customer vault template. A checkbox when creating a database adds starter groups (servers, network/Wi-Fi, Microsoft 365, mail, admin access, licenses): `Vault::add_customer_template`. Not planned for Mac and Android. Setting `save_only` follows with the flag below
- [x] `save_only` vault flag in `core/` (`Vault::save_only`/`set_save_only`), stored in the `.kdbx` custom data so it travels with the file and set by the customer vault template. A `save_only` vault is never offered for filling: `entries_for_url`, `entries_for_android_app`, `credential_identities`, `passkeys_for_rp` and `passkey_assert` return nothing, so Mac AutoFill, the browser extension and Android Autofill all skip it. Saving new logins into it, search and copy in the app still work
- [x] Windows, Linux and Android: switch `save_only` on and off (desktop: Settings > "This database"; Android: the Database page behind the shield icon, next to Encryption). Mac: not planned yet
- [x] Windows and Linux: switch between recent vaults on the unlock screen. Understated: a small "Recent…" link (shown from two remembered databases on) opens a quiet list of up to five names; picking one fills the path and key file
- [x] Android: the same recent list on the lock screen ("Recent…" under the database name, last eight). Each database keeps its own key file (`KeyFileStore` is per database now) and its own fingerprint secret
- [ ] Mac: the same recent list on the lock screen

## Open points

- [ ] **App Sandbox:** MVP runs without sandbox, because atomic save writes a temp file next to the
  database and the sandbox only grants access to the selected file. Needed for Mac App Store. Options:
  security-scoped bookmark on the parent folder, or `NSFileCoordinator` + `replaceItemAt` with a temp
  file in the app container. Decide before first public release. The remembered last database is
  a plain path today; with the sandbox it needs a security-scoped bookmark.
- [x] History limits: the `keepass` crate ignores `HistoryMaxItems` / `HistoryMaxSize` from the
  database metadata, so history grows without bound. Enforce both in the core on save.
- [x] Save a copy… escape hatch for ChangedOnDisk and missing/moved files (before daily use)
- [x] Third-party license notices (MIT notices, MPL-2.0 source pointer for UniFFI) before distribution

## Later / maybe

- [ ] iOS app (SwiftUI, same Swift package)
- [ ] Android and Mac sync (after the Android design is done): keep the `.kdbx` in a Nextcloud or Syncthing folder
  and pick it from the file picker. Needs the merge above, then a real test of saving into a Nextcloud-provided file
  (only plain files are tested). The self-hosted sync server further up stays the longer-term option
- [ ] Cloud storage providers (WebDAV, SFTP) — iCloud Drive/Dropbox work via file system first
- [ ] Desktop UI on [Rune](https://github.com/anomalyco/rune) instead of Tauri (native GPU renderer, AccessKit, `secure()` fields, `copy_secret`). Spike builds on macOS (unlock, list, copy) but the Debian build failed and screen readers (Orca, Narrator) are untested. Blockers: pre-release, git-rev dependency, no PRs upstream, licences outside the allowed list (MPL-2.0, Zlib, BSL-1.0, CC0)
