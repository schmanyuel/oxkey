# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Oxkey: native KeePass (KDBX) password manager for macOS. Rust core + UniFFI + SwiftUI. Android (Kotlin bindings) and a browser extension (WASM core) come later; see `docs/ROADMAP.md`.

## Rules

- **Clean-room, GPL-3.0.** Strongbox, MacPass, KeePassium, KeePassXC are UX/feature references only. Never read or copy their code. Reject GPL/AGPL dependencies (allowed: MIT, Apache-2.0, BSD; ISC only for `rqrr` (the QR decoder of the Tauri desktop app in `apps/desktop/`, never in `core/`); MPL-2.0 only for unmodified UniFFI and for unmodified transitive dependencies of the Tauri desktop app in `apps/desktop/` (never in `core/`); Unicode-3.0 only for Unicode data tables, as in `idna_mapping`/`unicode-normalization`; dev-only dependencies of `extension/` may also be MIT-0, ISC, 0BSD, CC0-1.0 or BlueOak-1.0.0).
- **Format, crypto and edit logic live in `core/` only.** The Swift UI has none, so Android and WASM reuse the same core.
- **Feature workflow** (on top of the global Git rules): run `make test` and `make build`, update `README.md` (Features) and tick the item in `docs/ROADMAP.md` before committing; after the merge into `main`, continue with the next roadmap item.
- Commit scopes: `core`, `macos`, `extension`, `desktop`.
- **Remotes.** `github` (private, `schmanyuel/oxkey`) carries only `main` plus release tags, never other branches. `gitea` carries `main`, tags and `backup/pre-clean-main` (the history before the 2026-12-03 rewrite that replaced a private commit email and a Tailscale hostname). That backup branch exists only on `gitea` and locally; never push it to `github`. History was rewritten once, so use `git push --force-with-lease` for `main` only after asking; the release tags still point at pre-rewrite commits.

## Commands

```sh
make build        # Rust core -> XCFramework (only if core/ changed) -> xcodegen -> Release app
make test         # cargo test + swift test + xcodebuild test
make notices      # regenerate THIRD_PARTY_NOTICES.md from Cargo.lock (CI checks it; fails on a license outside the allowed list)
make extension   # build the browser extension into dist/extension/ (chromium/ + Firefox zip)
make install      # build, quit running Oxkey gracefully, copy to /Applications, launch
OXKEY_AUTOFILL=1 make build   # also build the AutoFill extension (apps/macos/autofill.yml; paid team only)

(cd extension && npm test)                         # extension unit tests (node:test)
cargo test -p oxkey-core                           # core only (fast, no Xcode needed)
cargo test -p oxkey-core --test edit bin           # one integration test file, name filter
swift test --package-path apps/macos/OxkeyKit      # binding smoke tests
xcodebuild -project apps/macos/Oxkey.xcodeproj -scheme Oxkey -allowProvisioningUpdates \
  -destination 'platform=macOS' -derivedDataPath target/xcode \
  test -only-testing:OxkeyTests/VaultSessionTests/testUnlockWithFixtureLoadsTree

# KeePassXC compatibility tests (ignored by default)
KEEPASSXC_CLI=/Applications/KeePassXC.app/Contents/MacOS/keepassxc-cli cargo test -p oxkey-core -- --include-ignored
```

Generated, gitignored: `apps/macos/Oxkey.xcodeproj/` (from `apps/macos/project.yml` via XcodeGen; new Swift files need a regenerate, which `make` does), the XCFramework and `OxkeyKit/Sources/OxkeyKit/Generated/` (from `scripts/build-xcframework.sh`). After changing the core's exported API, rebuild before touching Swift code.

CI (`.gitea/workflows/ci.yml`) only runs `cargo build`/`cargo test` on Linux, so the core must stay platform-neutral.

## Architecture

```
apps/macos/Oxkey/         SwiftUI app; VaultSession.swift is the single state owner
apps/macos/OxkeyAutoFill/ Password AutoFill extension (sandboxed, ASCredentialProviderViewController)
apps/macos/Shared/        Swift files compiled into both app and extension (TouchIDStore, AutoFillShare)
extension/                MV3 browser extension (plain JS, Chromium + Firefox), talks to the app over native messaging
apps/macos/OxkeyKit/      Swift package wrapping the XCFramework + generated bindings
core/                     crate oxkey-core, exported via #[uniffi::export]
uniffi-bindgen/           binding generator binary used by the build script
```

**Core (`core/src/`)**
- `vault.rs`: `Vault` is the one UniFFI object. Everything the UI does goes through its methods (open/create/open_bytes, tree, search, entry CRUD, groups, recycle bin, save). IDs cross the FFI as UUID strings.
- Concurrency: `state: Mutex<State>` is held only briefly; `save_lock` serializes saves. `save()` clones a snapshot, runs the slow KDF outside the state lock, then checks the file's SHA-256 against the hash from open/last save (if different: opens the file and merges it via `merge.rs`, only when attachment IDs line up and every merged version checks out; otherwise `ChangedOnDisk`; `save()` returns true after a merge so the UI reloads) and writes via `save.rs::write_atomically` (temp file, fsync, rename, keeps permissions). `State.generation` bumps on every edit; a save clears `dirty` only if no edit happened during it.
- KDBX 3.1 opens fine; `needs_format_upgrade`/`upgrade_format` move it to KDBX 4 only after user confirmation. KDBX 4.0 is bumped to 4.1 on open.
- Attachments: never call the crate's `remove_attachment_by_name`/`add_attachment` over an existing name directly; they drop the history's references and can delete a binary that history still needs. Use `detach_attachment` in `vault.rs`, and `remove_unused_attachments()` after history shifts.
- `model.rs`: FFI records (`GroupNode`, `EntrySummary`, `EntryDetail`, `EntryDraft`, `CustomField`, `EntryIcon`). `EntryDraft` is the full edit payload; saving an entry keeps history.
- `passkey.rs`: KeePassXC's `KPEX_PASSKEY_*` fields as `EntryDetail.passkey` (left out of `custom_fields`; `set_fields` keeps them when the editor replaces custom fields), P-256 public key derived with `p256`. `Vault::passkeys_for_rp` / `passkey_assert` / `passkey_create` serve the browser extension's WebAuthn sign-in and registration (rpId check against the page origin, ES256, sign count 0, attestation `none`); the extension hooks `navigator.credentials.get`/`create` in a MAIN-world content script and the bridge asks Touch ID per request.
- `totp.rs` (KeePassXC `otp`, KeePass `TimeOtp-*`, legacy seeds, Steam), `generator.rs` (char sets, embedded EFF diceware wordlist), `error.rs` (`VaultError`, mapped to UI text in `VaultSession.message(for:)`).
- Tests are integration tests in `core/tests/` (`open`, `edit`, `save`, `create`) against synthetic fixtures in `core/tests/fixtures/` (regenerate with `make-fixtures.sh`).

**Mac app**
- `VaultSession` (`@MainActor @Observable`): states `locked/unlocking/unlocked`. Every edit goes through `mutate {}`, which reloads the tree, updates dirty/search/selection and triggers auto-save. `save()` runs `vault.save()` in `Task.detached`; an `attempt` token discards results from a session that was locked or reopened meanwhile. `PendingAction` + the unsaved prompt sequence lock/open/create/quit/close after a save.
- `TouchIDStore`: master password in the data-protection keychain with `.biometryCurrentSet`; needs a team-signed build (`DEVELOPMENT_TEAM` in the gitignored `apps/macos/Local.xcconfig`, included by `Config.xcconfig`; a new checkout or worktree needs its own copy). App runs without App Sandbox (atomic save writes next to the database).
- `QuickSearch` (global panel, shortcut configurable in Settings, default Shift+Cmd+Space), `AutoLockMonitor` (idle/sleep/screen lock), `Clipboard` (30 s clear, local-only).
- AutoFill: the sandboxed extension cannot read the database path, so `AutoFillShare` copies the encrypted file plus its original path into the app group container after every open and save (only while Oxkey is enabled in the AutoFill settings) and replaces the system's suggestions (`ASCredentialIdentityStore`) with `Vault::credential_identities`. The extension unlocks that copy with `Vault::open_bytes` on every request (Touch ID item shared via the keychain access group); URL matching is `Vault::entries_for_url`. The extension target lives in `apps/macos/autofill.yml`, included only with `OXKEY_AUTOFILL=1`: its entitlement needs a paid Developer Program team, the default build (free team) has no extension and `AutoFillShare` then never shares anything.
- Browser extension: `extension/` talks to `oxkey-native-host` (embedded helper, `apps/macos/OxkeyNativeHost/`), which relays frames over a Unix socket to `BrowserBridge` in the app. Browsers are paired once (shared secret in the keychain, HMAC challenge per connection); the toggle is Settings > Browser integration. The bridge reuses `VaultSession`, `Vault::entries_for_url` and `Vault::check_login`/`save_login`. Spec: `docs/specs/2026-10-23-browser-extension.md`.
- `Favicon.swift` is the app's only network access: when the user asks to download an entry icon, and after saving an entry with a URL and the default icon (`VaultSession.downloadIconIfDefault`, off with `Preferences.downloadIcons`).
- App tests in `apps/macos/OxkeyTests/` exercise `VaultSession` against real temp databases.

## Docs

- `docs/ROADMAP.md`: ordered backlog; the next unchecked item is the next feature.
- `docs/specs/2026-10-20-weakbox-mvp.md`: MVP scope and design decisions.

## graphify

This project has a knowledge graph at graphify-out/ with god nodes, community structure, and cross-file relationships.

Rules:
- Always navigate the repo with graphify instead of browsing source with grep/find/Read first. If graphify-out/graph.json is missing, build it with `/graphify` before exploring.
- For codebase questions, first run `graphify query "<question>"` when graphify-out/graph.json exists. Use `graphify path "<A>" "<B>"` for relationships and `graphify explain "<concept>"` for focused concepts. These return a scoped subgraph, usually much smaller than GRAPH_REPORT.md or raw grep output.
- If graphify-out/wiki/index.md exists, use it for broad navigation instead of raw source browsing.
- Read graphify-out/GRAPH_REPORT.md only for broad architecture review or when query/path/explain do not surface enough context.
- After modifying code, run `graphify update .` to keep the graph current (AST-only, no API cost).
