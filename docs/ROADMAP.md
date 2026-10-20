# Roadmap

MVP (in progress): open, browse, edit, save KDBX on macOS. See `docs/specs/2026-10-20-weakbox-mvp.md`.

All items below are committed follow-ups, roughly in order.

## Mac app

- [ ] Search (title, username, URL, notes, tags) and Quick Search window (global shortcut)
- [ ] Password generator (character sets + diceware)
- [ ] TOTP display and copy
- [ ] Touch ID unlock (key material in Keychain, biometric-gated)
- [ ] Recycle bin (KeePass-compatible) instead of hard delete
- [ ] Attachments: view, add, export
- [ ] Entry history: view and restore
- [ ] Create new database (KDBX 4, Argon2id, sane defaults)
- [ ] Auto-lock on idle / sleep / screen lock
- [ ] Tags, custom icons, favicons
- [ ] Merge on external change (instead of refusing save)
- [ ] macOS Password AutoFill extension (ASCredentialProviderViewController)
- [ ] Passkeys
- [ ] YubiKey challenge-response
- [ ] SSH agent (KeeAgent-compatible)
- [ ] Database audit (weak, reused, HIBP k-anonymity)
- [ ] Signing, notarization, Sparkle or App Store distribution
- [ ] CI: `cargo test`, `swift test`, app build on GitHub Actions

## Browser

- [ ] KeePassXC-Browser native-messaging protocol in the Mac app (reuse existing extension)
- [ ] Own browser extension (only if KeePassXC-Browser is not enough)

## Android

- [ ] Build `core` for Android with `cargo-ndk` (arm64-v8a, armeabi-v7a, x86_64)
- [ ] UniFFI Kotlin bindings, packaged as AAR
- [ ] Jetpack Compose app: unlock, browse, edit, save (via Storage Access Framework)
- [ ] Android Autofill service, biometric unlock

## Open points

- [ ] **App Sandbox:** MVP runs without sandbox, because atomic save writes a temp file next to the
  database and the sandbox only grants access to the selected file. Needed for Mac App Store. Options:
  security-scoped bookmark on the parent folder, or `NSFileCoordinator` + `replaceItemAt` with a temp
  file in the app container. Decide before first public release.
- [ ] Hard delete in MVP — replace with recycle bin (see Mac app list).

## Later / maybe

- [ ] iOS app (SwiftUI, same Swift package)
- [ ] Cloud storage providers (WebDAV, SFTP) — iCloud Drive/Dropbox work via file system first
