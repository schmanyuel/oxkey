# Weakbox MVP Spec

Date: 2026-10-20

## Goal

A native macOS password manager for KeePass/KeePassXC `.kdbx` databases, with Strongbox-like UX
(Apple-premium, minimal but not too minimal). MVP: open, read, edit and save a KDBX database.
Android app and browser extension follow later (see `docs/ROADMAP.md`).

## Decisions

- **Clean-room, MIT.** Strongbox (AGPL-3.0, "source available"), MacPass, KeePassium and KeePassXC
  (all GPL) are feature/UX references only. Nobody working on Weakbox reads or copies their source
  code. Allowed inputs: public docs, file-format specs, screenshots, using the shipped apps.
  Dependencies must be MIT/Apache-2.0/BSD/ISC/Zlib-compatible; MPL-2.0 is allowed for unmodified
  dependencies (UniFFI), since its copyleft is per file.
- **Rust core + native UI.** `core/` (Rust) owns the KDBX format, crypto, edit model and safe save.
  Bindings via UniFFI: Swift now, Kotlin for Android later. UI is native per platform (SwiftUI on Mac,
  Jetpack Compose on Android). No crypto or format logic in UI code.
- **KDBX library:** `keepass` crate (keepass-rs, MIT) v0.17.x. KDBX4 writing is marked experimental
  upstream, so the core owns data-preservation and compatibility tests against KeePassXC-written files.
- **Browser integration (later):** implement the KeePassXC-Browser native-messaging protocol, so the
  existing KeePassXC-Browser extension works before any own extension exists.
- **Name/branding:** never use "Strongbox" name, icons or artwork.

## MVP scope

1. Open a `.kdbx` (KDBX 3.1 and 4.x) with password, key file, or both.
2. Browse groups (sidebar tree), entries (list), entry detail (title, username, password hidden by
   default, URL, notes, custom fields read-only).
3. Copy username/password to clipboard; clipboard clears after 30 s if unchanged.
4. Create, edit and delete entries; create, rename and delete groups.
5. Save (Cmd+S) without losing data the UI does not show (attachments, history, custom fields,
   custom icons, metadata). Save is atomic. Save refuses if the file changed on disk since open.
6. Lock (Cmd+L) drops the decrypted database from memory.

## Non-goals (MVP)

Touch ID, password generator, TOTP, search, AutoFill, browser integration, sync/merge, recycle bin,
attachments/history UI, YubiKey, creating new databases, iOS, Android. All in `docs/ROADMAP.md`.

## Platform

- macOS 14+ (uses `@Observable`), Swift 6, Xcode 27, Rust stable (1.99 at time of writing).
- Apple Silicon and Intel (universal XCFramework).
