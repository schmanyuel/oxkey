# Oxkey

A native KeePass (KDBX) password manager for macOS, inspired by the UX of apps like Strongbox. Clean-room, MIT-licensed.

Oxkey opens, edits and saves standard `.kdbx` databases, so the same file keeps working in KeePassXC and other KeePass clients. The macOS app comes first. An Android app and a browser extension are on the [roadmap](docs/ROADMAP.md).

## Status

Early MVP, not audited. Do not trust it with real passwords unless you have backups of your database. Work on a copy while you evaluate it.

## Features

- Open KDBX 3.1 and 4.x databases with a password, a key file, or both.
- Create a new KDBX 4 database (Argon2id, 64 MiB) with a password and an optional existing key file.
- Browse groups and entries; copy username and password. Unlocking opens "All Entries" (every entry outside the Recycle Bin, sorted by title, each with its group) with the first entry selected. The sidebar shows how many entries each group holds. The window title names the group shown; search results name the group of each entry.
- Oxkey orange (from the app icon and the browser extension) is the accent colour for selection, buttons and focus while the system accent colour is Multicolor; any other system accent colour wins.
- Search entries by title, username, URL, notes and tags (all words must match; passwords are not searched).
- Quick Search from any app with Shift+Cmd+Space (changeable in Settings): a floating panel where Return copies the password, Cmd+B the username and Cmd+T the one-time code, Cmd+E opens the entry in the editor of the main window. A locked database asks for Touch ID first. Can be turned off in Settings.
- Password generator in the entry editor: character sets with length, or Diceware passphrases from the EFF wordlist, with a strength estimate.
- One-time codes (TOTP) with countdown and copy, read from KeePassXC (`otp`) and KeePass (`TimeOtp-*`) entries, including Steam Guard codes. Set up TOTP in the entry editor from a secret key, an `otpauth://` URI or a QR code image (pasted screenshot or file); it is stored in the KeePassXC format. The TOTP fields themselves are not listed with the custom fields.
- The clipboard clears after 30 seconds and stays on this Mac (no Universal Clipboard).
- Attachments: Quick Look, Save As, add by button or drag and drop, remove. Replacing or removing a file keeps the previous version in the entry history. Quick Look works on a temporary copy that only you can read, deleted when the preview closes and on lock.
- Import (File > Import…): CSV exports of Chrome, Edge, Firefox, Safari, Bitwarden, 1Password and KeePassXC, any CSV with a header row, Bitwarden JSON (unencrypted; logins with their passkey, notes, cards, identities, SSH keys and custom fields, hidden ones stay protected), 1Password 1PUX (logins, cards, identities and other items with their fields; archived items go to an Archive group; attachments and password history are not imported, the review says so) and KeePass 2 XML (attachments and history are not imported; the review says so) and Psono CSV (recognized by its header; every item type, folders, one-time codes, custom fields and tags; passkeys are not imported, the review says so). Oxkey recognizes the columns; you check and change what each one becomes before anything is written. Entries go into a new group, folders become subgroups, one-time codes become TOTP.
- Create, edit and delete entries and groups, including custom fields (add, rename, remove, protect) and tags (chips on the entry; click one to search for it). Edits keep entry history, oldest first like KeePass and KeePassXC. The entry shows its older versions; any of them can be viewed and restored, attachments included, and the replaced version goes into the history. The history is capped by the database's own limits (`HistoryMaxItems` and `HistoryMaxSize`, KeePass defaults of 10 versions and 6 MiB when it sets none, negative means unlimited): the oldest versions go first, after an edit or a merge, and binaries only they used go with them. Delete moves to a KeePass-compatible Recycle Bin, with Restore and Empty Recycle Bin; deleting inside the bin is permanent and asks first. Drag an entry or a group onto a sidebar group to move it; dropping an entry on the Recycle Bin deletes it.
- Icons: entries and groups show their KeePass icon (the 69 built-in ones as SF Symbols, or a custom image stored in the database) in the lists, the sidebar, the entry and Quick Search. An entry with the default key icon shows its first letter on a graphite tile instead, as in the browser extension. Pick a built-in icon or any image (scaled to 64×64) in the entry editor, or download a website's favicon with "Download Favicon". An entry saved with a URL and the default icon gets its website's favicon automatically (Settings: "Download website icons automatically", on by default; turn it off and websites are only contacted when you click "Download Favicon"). Groups with the standard folder icon get a symbol and colour from their name (English and German keywords); "Change Icon…" on a group stores a built-in icon in the database. "Download Website Icons…" (File menu and entry list) fetches favicons for every entry with a URL and the default icon after asking; Oxkey offers it after each import.
- Atomic save that preserves attachments, history, custom fields and custom icons.
- Saves automatically after every edit (can be turned off in Settings), and shows "Saved" when it did. Editing continues while a save runs.
- Locks itself after 5 minutes without input (configurable) and when the Mac sleeps or the screen locks. Unsaved changes are saved first.
- Merges changes that another app or device made to the file (sync, KeePassXC) when saving: newer edits win, the other version goes into the entry history, deletions of entries and groups both sides know carry over. A merge that would lose anything (say, an entry added to a group the other side deleted) is refused. If both sides changed attachments in a way that cannot be reconciled, it asks to reopen instead of overwriting.
- Save a Copy… (File menu, and in the alert when a save fails) writes the database as it is in memory to a new file you choose, so a failed save (file changed by another app and not mergeable, moved, unreachable) never costs you your edits. The original file and the open database stay as they are; saving over the open database itself is refused.
- A KDBX 3.1 database is upgraded to KDBX 4 only after you confirm.
- Lock with Cmd+L to drop the decrypted database from memory.
- Passkeys, stored as KeePassXC and Strongbox store them (`KPEX_PASSKEY_*` fields), so passkeys from those apps and from a Bitwarden JSON import (P-256 keys) are kept in the database. An entry shows its passkey read-only: website, username, credential ID, user handle and public key. Revealing or copying the private key asks for Touch ID or the Mac's password first. In the browser extension (Chromium browsers and Firefox, no paid Apple team needed) a site's "sign in with a passkey" is answered by Oxkey when a stored P-256 passkey fits the site and you confirm with Touch ID or the Mac's password; otherwise, in iframes, for autofill-style requests, or when Oxkey is locked, the browser's own dialog appears. A site's "create a passkey" is answered the same way (ES256 only): Oxkey asks for Touch ID and saves a new entry titled with the site's name; a site that already has a passkey for the account gets the "already registered" error. With several passkeys for a site, a card at the top right of the page (the save card's slot) asks which account signs in (arrow keys and Return, Esc cancels) before Touch ID. Cancelling answers the site with "cancelled", not with the browser's own dialog. Signing in through macOS AutoFill is not supported (it needs a paid Apple team).
- The unlock screen puts Touch ID first. It and the vault share one look: near-black with an orange horizon glow, dark in light and dark appearance. In the vault the glow runs under the sidebar and a bare toolbar (no glass panel or capsules), the selection is a soft orange pill, and subgroups hang on a hairline that fades out. Unlocking fades the vault in (skipped with Reduce Motion); locking is instant.
- Touch ID unlock per database (opt-in checkbox). The master password is kept in the data protection keychain, readable only after Touch ID, on this Mac only, and invalidated when fingerprints change. Every 7, 14 or 30 days (or never; Settings) the unlock screen asks for the master password instead, so you do not forget it; Touch ID works again after a correct entry.
- Audit Passwords… (File menu) lists weak passwords (zxcvbn score below 3) and entries that share a password; the recycle bin and empty passwords are left out. A button checks the passwords against Have I Been Pwned: only the first 5 characters of each SHA-1 hash are sent, never the password, and only when you press it.
- Remembers the last opened database and asks for Touch ID right at launch when it is set up.
- Save/Discard prompt on lock, close and quit when there are unsaved changes.
- Password AutoFill in Safari and other apps, in builds made with `OXKEY_AUTOFILL=1 make build` (the extension needs an entitlement Apple only grants to paid Developer Program teams). Turn on Oxkey in System Settings > General > AutoFill & Passwords). Login forms suggest the usernames of entries whose URL fits the website (same host or a parent domain; `www.` is ignored); choosing one, or choosing Oxkey to see all fitting entries and search the rest, asks for Touch ID or the master password every time. The AutoFill extension is sandboxed and reads an encrypted copy of the database that Oxkey refreshes after each open and save, so it shows the state of the last open or save in Oxkey. It is only kept while AutoFill is on. Databases that need a key file are not supported yet.
- Browser extension for Brave, Helium, ungoogled-Chromium and Firefox, fed by the running Mac app over native messaging (no network, no copy of the database in the browser). Setup: turn on "Browser integration" in Oxkey's Settings, run `make extension`, then load `target/extension/chromium/` unpacked with developer mode on (fixed extension ID `hkjkkehihiaoemcmdhfmifdblcogfjna`) or install the signed Firefox `.xpi` built from `target/extension/oxkey-firefox.zip` (unlisted AMO signing) and grant "Access your data for all websites" in the add-on's permissions. The first connection asks you to confirm pairing in Oxkey. Keyboard first: a dropdown under login and one-time-code fields (Cmd+Shift+L opens it for the focused field, Cmd+Shift+Y opens the toolbar popup; remap both in the browser's shortcut settings), fill of logins and TOTP codes, a generator on new-password fields that saves the entry at once, a save or update card after a login form is submitted, and a popup with search, copy and new entry. Matching uses the core's rules, so a different port is a different site. Locked databases are unlocked in the Mac app first.

Not in the MVP: sync. See the roadmap.

## Architecture

```
SwiftUI app (apps/macos/Oxkey)
        |
OxkeyKit  Swift package + XCFramework (apps/macos/OxkeyKit)
        |   UniFFI-generated bindings
oxkey-core  Rust (core/)  ->  keepass crate
```

The Rust core owns the KDBX format, crypto, the edit model and the atomic save. It wraps the MIT-licensed [`keepass`](https://crates.io/crates/keepass) crate. UniFFI generates the Swift bindings today and Kotlin bindings for Android later. The UI contains no crypto or format logic.

## Requirements

- macOS 14 or later, Apple Silicon or Intel
- [Rust](https://rustup.rs) (stable) and both macOS targets:
  ```sh
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  ```
- Xcode (with command line tools), signed in with an Apple ID (Xcode > Settings > Accounts). A free personal team is enough. Touch ID needs a team-signed build for its keychain access group; set `DEVELOPMENT_TEAM` in `apps/macos/project.yml` to your own team ID. Free-team builds expire after 7 days, then build again.
- [XcodeGen](https://github.com/yonaskolb/XcodeGen): `brew install xcodegen`
- Optional, for regenerating fixtures and the compatibility tests: `brew install --cask keepassxc`

## Build and install

From the repo root:

```sh
make install    # builds the app and copies it to /Applications
make test       # Rust, Swift package and app tests
```

`make build` only builds. The Rust core and the Xcode project are rebuilt only when their inputs changed. Free-team builds stop launching after 7 days; run `make install` again then.

The steps behind it, also from the repo root:

```sh
scripts/build-xcframework.sh          # Rust core -> OxkeyKit XCFramework + Swift bindings
(cd apps/macos && xcodegen)           # generates apps/macos/Oxkey.xcodeproj
open apps/macos/Oxkey.xcodeproj
```

Then run the `Oxkey` scheme in Xcode, or build from the command line (`-allowProvisioningUpdates` lets Xcode create the signing certificate and profile):

```sh
xcodebuild -project apps/macos/Oxkey.xcodeproj -scheme Oxkey -configuration Release -derivedDataPath target/xcode -allowProvisioningUpdates build
```

The app lands in `target/xcode/Build/Products/Release/Oxkey.app`. The XCFramework and the generated Swift bindings are build output and are not committed, so run the script again after you change anything in `core/`.

## Tests

From the repo root:

```sh
cargo test -p oxkey-core
swift test --package-path apps/macos/OxkeyKit
xcodebuild test -project apps/macos/Oxkey.xcodeproj -scheme Oxkey -destination 'platform=macOS' -allowProvisioningUpdates
```

The last two need the XCFramework and the Xcode project from the Build step.

To also run the tests that check files against KeePassXC itself:

```sh
KEEPASSXC_CLI=/Applications/KeePassXC.app/Contents/MacOS/keepassxc-cli cargo test -p oxkey-core -- --include-ignored
```

The test databases are synthetic. See [`core/tests/fixtures/README.md`](core/tests/fixtures/README.md).

## Repository layout

```
core/                 Rust core (crate oxkey-core) and its tests and fixtures
uniffi-bindgen/       Binding generator used by the build script
scripts/              build-xcframework.sh, make-app-icon.swift/.sh (draws the AppIcon.icon layers)
apps/macos/
  project.yml         XcodeGen spec for the app
  Oxkey/              SwiftUI app
  OxkeyKit/           Swift package around the XCFramework
  OxkeyTests/         App tests
docs/                 MVP spec and roadmap
```

## Roadmap

[docs/ROADMAP.md](docs/ROADMAP.md) lists what comes next. The headline items:

- Import from other password managers
- Self-hosted sync server (stores only the encrypted `.kdbx`) and a browser extension built on a WASM build of the core
- Android app using the same core through Kotlin bindings

The MVP scope and design decisions are in the [MVP spec](docs/specs/2026-10-20-weakbox-mvp.md).

## Clean-room development

Strongbox, MacPass, KeePassium and KeePassXC are references for features and UX only. No code from them is read or copied. Oxkey is an independent project and does not use Strongbox's name, icons or artwork.

## License

[MIT](LICENSE), Copyright (c) 2026 schmanyuel. Dependencies are MIT, Apache-2.0 or BSD licensed, plus MPL-2.0 for the unmodified UniFFI. Their license texts are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), which the app also ships (app menu > Third-Party Notices). The passphrase generator uses the [EFF large wordlist](https://www.eff.org/dice) (CC BY 3.0, Electronic Frontier Foundation), embedded unmodified as `core/src/eff_large_wordlist.txt`.
