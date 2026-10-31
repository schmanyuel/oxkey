# Desktop port (Windows first, Linux ready)

## Goal

A desktop app for Windows with the same daily workflow as the Mac app: unlock a KDBX, browse,
search, edit, save. Linux comes later through the same code; platform-specific parts sit behind
`cfg` in one module. The core stays the only place for format, crypto and edit logic.

Non-goals for the first version: biometric unlock (the master password is asked on every unlock),
browser extension bridge, global quick search, import UI, auto-update, installer signing.

## Decisions

- **Tauri 2** with `oxkey-core` linked as a normal Rust crate (no UniFFI). Tauri and its plugins
  are MIT/Apache-2.0; the MPL-2.0 transitive crates are allowed only unmodified and only under
  `apps/desktop/` (CLAUDE.md). `make notices` has to scope them there.
- **Frontend:** `apps/desktop/` (sources in `src/`), TypeScript + Vite + Preact (all MIT). No router, no state library.
- **DTOs:** `serde` is already a dependency of the core, so the FFI records get
  `#[derive(serde::Serialize)]` next to `uniffi::Record`. No hand-written mirror structs.
- **Session layer** (`apps/desktop/src-tauri/src/session.rs`) ports the orchestration of
  `VaultSession.swift`: states locked/unlocking/unlocked, an `attempt` token that discards stale
  results, `mutate` (run edit, report dirty, emit `tree-changed`, auto-save), `request_lock` with
  the unsaved prompt, quit/close through the same path. It does **not** re-implement dirty
  tracking, save/merge, atomic write, history limits, attachments, URL matching, TOTP, search or
  the generator; those are core calls.
- **Secrets stay in Rust.** Copying a field reads the secret in Rust; the webview gets a password
  only on an explicit, timed reveal. The webview wipes its state on the `locked` event.
- **Platform seam** `src-tauri/src/platform/{mod,windows,linux}.rs`: sensitive clipboard set and
  clear-if-unchanged (Windows: exclude from history and cloud clipboard), idle seconds
  (`GetLastInputInfo`; Wayland has none, so Linux falls back to in-app input), session lock and
  suspend, data dir. Everything else is shared.
- **Webview hardening:** strict CSP (no inline script, no remote content), minimal capabilities,
  navigation blocked, devtools off in release, `WDA_EXCLUDEFROMCAPTURE` as a preference on Windows.
- **Tests:** core tests run on Windows in CI (done). Session logic is tested in Rust against temp
  databases like `OxkeyTests/VaultSessionTests`. UI tests use `tauri-driver` (Windows and Linux).

## Slices, in build order

1. Workspace member `apps/desktop/src-tauri` links the core; builds on Windows in CI.
2. `Session` state machine without UI (unlock, lock, attempt token, mutate, dirty, auto-save).
3. Commands + DTOs for queries and entry CRUD.
4. Read-only UI: unlock, tree, list, detail, search, TOTP, timed reveal.
5. Editing UI and save: editor, groups, recycle bin, unsaved prompt, format upgrade, `ChangedOnDisk`, save a copy.
6. Platform seam: clipboard, idle lock, suspend lock, capture exclusion.
7. After the MVP: quick search, native messaging host (named pipe on Windows), import, audit,
   history, attachments, installer.

## Open risks

- Secrets in JS strings cannot be zeroed; mitigated by timed reveal only.
- Wayland has no global shortcut and no idle source; Linux ships with that gap or later via portals.
- Browser extension on Windows needs a named-pipe bridge; `BrowserBridge` is Swift today and
  would be rewritten in Rust (spec: `2026-10-23-browser-extension.md`).
- `write_atomically` replaces the file by rename; on Windows this can fail while a virus scanner or
  sync client holds the file. Needs a retry and a test (slice 1).
- Windows installer signing needs a certificate.
