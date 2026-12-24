<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/banner-dark.svg">
  <img alt="Oxkey, a native KeePass password manager for macOS" src="docs/assets/banner-light.svg" width="100%">
</picture>

<br>

[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-E8643C?style=flat-square)](LICENSE)
![macOS 14+](https://img.shields.io/badge/macOS-14%2B-1C1C21?style=flat-square&logo=apple&logoColor=white)
![Rust core](https://img.shields.io/badge/core-Rust-1C1C21?style=flat-square&logo=rust&logoColor=white)
![KDBX 3.1 and 4](https://img.shields.io/badge/KDBX-3.1%20%7C%204-1C1C21?style=flat-square)

**[Features](docs/FEATURES.md)** &nbsp;&nbsp; **[Quickstart](#quickstart)** &nbsp;&nbsp; **[Browser extension](#browser-extension)** &nbsp;&nbsp; **[SSH](docs/SSH.md)** &nbsp;&nbsp; **[Security](docs/SECURITY.md)** &nbsp;&nbsp; **[Building](docs/BUILDING.md)** &nbsp;&nbsp; **[Roadmap](docs/ROADMAP.md)**

</div>

<br>

Oxkey opens, edits and saves standard `.kdbx` files, so the same database keeps working in KeePassXC, KeePassium and every other KeePass client. On the Mac it is a SwiftUI app on a Rust core, with Touch ID, a global Quick Search and a browser extension that talks to the running app without any network. The same core runs a Tauri app for [Windows and Linux](#windows-and-linux) and a native [Android](#android) app.

<p align="center">
  <img alt="The Oxkey vault: groups, entries and an entry with a one-time code" src="docs/assets/screenshot-vault.png" width="860">
</p>

> [!WARNING]
> Early MVP, not audited. Work on a copy of your database and keep backups until you trust it.

## Why Oxkey

- **Your file, your format.** No account, no cloud, no lock-in. The database is a plain KDBX file you can put in iCloud Drive, Syncthing or a git repo.
- **Native.** SwiftUI, Touch ID, Quick Look, the system keychain. No Electron.
- **One core.** Format, crypto and edit logic live in a Rust crate. The UI has none, so Android and a WASM browser build reuse the same code.
- **Safe saves.** Every save is atomic. If another app changed the file meanwhile, Oxkey merges both versions or refuses and offers *Save a Copy…*, so a failed save never costs you edits.

## What it does

| Area | What you get |
|---|---|
| **Unlock** | Password, key file or both. Create a key file and add, change or remove the master key of an existing database (File > Change Master Key…). Touch ID per database, auto-lock on idle, sleep and screen lock. |
| **Find** | Search across title, username, URL, notes and tags. Quick Search from any app with <kbd>⇧</kbd><kbd>⌘</kbd><kbd>Space</kbd>. |
| **Fill** | One-time codes (TOTP, Steam Guard), passkeys, a password generator with character sets or Diceware. The clipboard clears after 30 seconds. |
| **Sections** | The sidebar lists Passkeys and SSH Keys in their own automatic sections next to All Entries, once the database has any. |
| **SSH agent** | Optional: add keys in SSH Keys… (File menu) and offer the SSH keys stored in entries the way KeePassXC and KeeAgent store them, at `~/.ssh/oxkey-agent.sock`, while a database is unlocked. Ed25519, ECDSA and RSA; a key can ask for Touch ID on every use. |
| **Keep** | Attachments, entry history with restore, a KeePass-compatible Recycle Bin, custom fields, icons and favicons. |
| **Import** | Chrome, Edge, Firefox, Safari, Bitwarden, 1Password (CSV and 1PUX), KeePassXC, KeePass 2 XML, Psono. You review the column mapping before anything is written. |
| **Audit** | Weak and reused passwords. The Have I Been Pwned check sends only the first 5 characters of each SHA-1 hash, and only when you press the button. |

The [complete feature list](docs/FEATURES.md) covers the details.

## Quickstart

Oxkey builds from source on macOS 14 or later. Set up once:

```sh
# Needs Xcode (App Store) and Rust (https://rustup.rs)
brew install xcodegen
rustup target add aarch64-apple-darwin x86_64-apple-darwin

git clone https://github.com/schmanyuel/oxkey.git && cd oxkey
```

Then pick one:

| | **A. Without an Apple team** | **B. With your Apple team** |
|---|---|---|
| Command | `make install-basic` | `make install` |
| Setup | none | your team ID in `apps/macos/Local.xcconfig` (below) |
| Touch ID unlock | no | yes |
| Browser extension pairing | no | yes |
| Expires | never | after 7 days with a free team, run it again (or see [launchd](#rebuild-automatically-with-launchd)) |
| AutoFill | no | only with a paid Developer Program team |

Both build the app, copy it to `/Applications` and launch it. `make build-basic` and `make build` only build, into `dist/macos/`.

**Your team ID (option B).** Sign in with any Apple ID in Xcode (Settings > Accounts), which creates a free personal team, and build once so Xcode makes a signing certificate. Then print the team ID and save it:

```sh
echo "DEVELOPMENT_TEAM = $(security find-certificate -c 'Apple Development' -p \
  | openssl x509 -noout -subject | sed -n 's/.*OU=\([A-Z0-9]*\).*/\1/p')" > apps/macos/Local.xcconfig
make install
```

`Local.xcconfig` is gitignored, so the ID stays on your machine. Without it, `make install` stops at signing; use `make install-basic` instead. Each new checkout or worktree needs its own copy.

All requirements, tests and the other platforms are in [docs/BUILDING.md](docs/BUILDING.md), and [Windows and Linux](#windows-and-linux) and [Android](#android) have their own sections below.

Open a `.kdbx` file, or create a new one with File > New. To try it without risking anything, use a synthetic database from `core/tests/fixtures/` (password `weakbox-test`) and work on a copy.

### Rebuild automatically with launchd

A free-team build stops launching after 7 days. `make cron` rebuilds Oxkey, quits a running instance, replaces `/Applications/Oxkey.app` and leaves it closed, so a LaunchAgent can run it unattended.

Set the agent up with one command:

```sh
make cron-setup
```

It writes `~/Library/LaunchAgents/local.reinstall-oxkey.plist` for this checkout, creates the log folder `~/Library/Logs/oxkey/` (`reinstall-oxkey-cron.out.log` and `.err.log`) and loads the agent. If the agent is already loaded it does nothing; `FORCE=1 make cron-setup` rewrites the plist and reloads it (for example after you moved the checkout). The first run starts right away and quits a running Oxkey.

Stop it (by label, so it also works after you edited the plist):

```sh
launchctl bootout gui/$(id -u)/local.reinstall-oxkey
```

The job runs at every load and then every 5 days, inside the 7-day limit. The job does not pull; run `git pull` in the checkout yourself.

## Windows and Linux

A Tauri app in `apps/desktop` runs on the same core, with the same automatic Passkeys and SSH Keys sections in the sidebar. Two things exist only here so far:

- **Customer vaults.** Tick "Customer vault" when creating a database to start with groups for servers, network and Wi-Fi, Microsoft 365, mail, admin access and licenses. Such a vault is save only: the browser extension and the system never get logins from it, but you can still save new logins into it, search and copy. Settings switches save only on or off for any open database.
- **Recent databases.** A small "Recent…" link on the unlock screen lists the last five databases.

To build on Linux, install `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libdbus-1-dev`, `libssl-dev`, Rust and Node 22, then:

```sh
# Debian, Ubuntu (.deb and .rpm land in target/release/bundle/)
(cd apps/desktop && npm ci && npm run tauri build)
sudo apt install ./target/release/bundle/deb/*.deb

# Arch, CachyOS, Manjaro
(cd packaging/arch && PKGDEST=../../dist/linux makepkg -sif)

# On a Mac: build the Linux packages in Docker
scripts/build-linux-packages.sh
```

Windows and the full list of dependencies are in [Building](docs/BUILDING.md#windows-and-linux).

## Android

A native app in `apps/android` (Jetpack Compose, Android 10 or later) on the same Rust core. It wears the Mac app's look: the dark Horizont unlock screen, the same group symbols and colours, All Entries with counts. It has no network permission and blocks screenshots and the recents thumbnail.

| Area | What you get |
|---|---|
| **Unlock** | Pick a `.kdbx` with the system file picker. Master password, key file or both; after the first unlock a fingerprint. With a key file the fingerprint keeps the password, and Oxkey remembers where the key file is (never its contents) and reads it again, so neither has to be picked again. "Recent…" under the database name lists the last eight databases you opened; picking one switches to it, with its own key file and fingerprint. The fingerprint prompt comes up by itself when the app opens or the vault locked itself meanwhile; cancel it to type the password. The vault locks 30 seconds after it leaves the screen, or at once when the screen turns off, and saves pending changes first. |
| **Find** | Search, entry details with reveal, copy (the clipboard clears after 30 seconds) and one-time codes. Attachments are listed with name and size, and each can be saved into a file you pick. |
| **Edit** | Create, edit and delete entries and groups (a group can take any of KeePass' 69 built-in icons, shown as on the Mac); a delete goes to the Recycle Bin, and from there for good. The editor has a password and passphrase generator and custom fields (add, remove, protect). An entry's history restores an older version. A group's page has a button to move it into another group (not into itself, its own subgroups or the recycle bin). Files up to 32 MB can be attached to an entry and removed again; a removed attachment stays in the entry's history. Changes save automatically. |
| **Database** | The shield icon opens the database settings: change the cipher and the Argon2id settings (Oxkey re-encrypts the file), and switch "Save only" on for a customer's database, so Autofill and the browser never get logins from it. |
| **Autofill** | Logins on web pages and in native apps, and saving new ones. [Details below](#autofill-on-android). |

Not there yet: moving entries, and opening an attachment in another app (it would need a plaintext copy in the cache).

### Saving into a picked file

Android cannot replace a picked file atomically, so every save:

1. Checks that the file is unchanged since Oxkey last read it. If another app or a sync client changed it, Oxkey merges that version into the open vault: the newer entry wins and the other goes into its history. A file that cannot be merged safely refuses with "The file changed outside Oxkey".
2. Keeps a private copy of the previous version.
3. Reads the result back and restores the copy if it does not match.

A file picked earlier with read access only stays read-only until you pick it again.

### Autofill on Android

Turn it on under Settings > Passwords & accounts > Autofill service. Chrome also needs its own "Autofill using another service" switch.

- **Web pages.** Chrome, Firefox, Brave, Edge, Vivaldi, DuckDuckGo and other known browsers, each checked by package name and signing certificate. Other apps never get web logins.
- **Native apps.** An entry whose URL is `androidapp://<package name>` fills that app, for example `androidapp://com.example.shop`. The package must match exactly. On Android 12 and later the app also gets the entries of the sites it has verified App Links for, so one entry with the website URL fills both the site and its app (read locally, no network).
- **Several URLs per entry.** Besides the URL field an entry can carry more addresses: websites and Android apps (stored as the additional-URL fields `KP2A_URL`, `KP2A_URL_1`, ... of Keepass2Android and KeePassXC). In the Android editor, **Add website** adds an address and **Add app** picks an installed app from a list; the entry page shows apps by name. The core matches all addresses for sites, apps, AutoFill suggestions, saving a login and search. Oxkey only rewrites the fields when you change the list. The Mac editor has the same list under **URL** (**Add URL**, minus to remove) and the entry page shows every address as its own URL row; the desktop app still shows the fields as custom fields.
- **Choosing.** The sheet always lists the logins of the database: those for the page or app on top, the rest below under "Other logins", with a search field. A tap fills that one, even if it was made for another site or app. Nothing is filled without a tap, and a database marked `save_only` still offers nothing.
- **Filling.** The suggestion is a small Oxkey row in the dropdown, and on Android 11 and later also a chip above the keyboard if the keyboard supports it. Tapping it slides up a sheet that asks for your fingerprint or master password, fills, shows a check and slides away. Nothing stays unlocked in the service.
- **Key files.** Oxkey remembers where the key file is, never its contents, and reads it for each fill; if the file moved, the sheet says so. When the key file is the only credential, autofill first asks for your fingerprint, PIN or pattern, and refuses on a phone without a screen lock.
- **Saving.** When you submit a login form, Android offers to save it. Oxkey's sheet asks for your fingerprint or master password, then shows "Save login" or "Update password?". Nothing is written before you confirm. Sign-up and change-password forms are skipped.

### Build

You need Android Studio (SDK and JDK), the NDK and `cargo-ndk`; [Building](docs/BUILDING.md#android) has the setup.

```sh
make android           # core for three ABIs, Kotlin bindings, debug APK
make android-install   # installs the debug build on the connected phone or emulator
```

## Browser extension

Brave, Chromium and Firefox get a dropdown under login and one-time-code fields, autofill, a generator for new passwords (also on signup forms the extension does not recognise: dice button in the toolbar popup or right click on the toolbar icon; without a password field on the page the dice button opens a new entry with a generated password), a save card after login forms (for a changed password: update one of the entries, or "New entry" with its group picked right below; for a login that another site's entry already holds: add this site's URL to that entry instead of saving a second one) and passkey sign-in. A login that was not saved yet waits in the toolbar popup under "Pending logins"; ✕ (or ⌘⌫) discards it. A fill is confirmed on the field icon with a brief ring, and the save card shows "Saved to Oxkey" with an "Open in Oxkey" button (the group is picked from a filterable tree, the last one preselected; entries show their icons as transparent PNGs) before it closes. Reduce motion turns the animations off. The extension never holds a copy of your database: it talks to the running Oxkey app (Mac, Windows or Linux) over native messaging.

```sh
make extension   # builds dist/extension/chromium/ and the Firefox zip
```

Turn on *Browser integration* in Oxkey's Settings, load `dist/extension/chromium/` unpacked, and confirm the pairing in the app. The Firefox setup is in the [feature list](docs/FEATURES.md).

## How it fits together

```
SwiftUI app            apps/macos/Oxkey
      |
OxkeyKit               Swift package + XCFramework
      |  UniFFI-generated bindings
oxkey-core             Rust, core/   ->   keepass crate
```

The core owns the KDBX format, crypto, the edit model and the atomic save. It wraps the MIT-licensed [`keepass`](https://crates.io/crates/keepass) crate, and UniFFI generates the Swift and Kotlin (Android) bindings. [docs/BUILDING.md](docs/BUILDING.md) has the build steps, the tests and the repository layout.

## Website

`website/` holds the project website, German at `/` and English at `/en/`. It is static HTML and CSS with a few lines of JavaScript (header on scroll, active section, mobile menu), built by a small Node script without any npm packages. The design lives in `design/oxkey.pen`.

```sh
make website       # build into dist/website/
make website-dev   # preview on http://localhost:4321/, rebuilt on every change
```

Links the pages point to (download, source, imprint, privacy) are in `website/site.config.mjs`; the download link is a placeholder until there is a release. The pages load nothing from other hosts and bring no third-party assets: they use the system fonts (SF Pro and SF Mono on Apple devices) and icons drawn for the site in `website/src/assets/icons/`.

## Roadmap

The [roadmap](docs/ROADMAP.md) lists what comes next: a self-hosted sync server that stores only the encrypted `.kdbx`, a browser extension built on a WASM build of the core, and on Android Autofill that links apps to their websites. The scope and design decisions are in the [MVP spec](docs/specs/2026-10-20-weakbox-mvp.md).

## Documentation

Everything lives in [`docs/`](docs/); there is no separate wiki.

| Doc | What it covers |
|---|---|
| [Features](docs/FEATURES.md) | The complete feature list. |
| [SSH keys and the SSH agent](docs/SSH.md) | How keys are stored and served to `ssh`, and how to set it up (including the `~/.ssh/config` backup). |
| [Encryption and security](docs/SECURITY.md) | What protects a database, what does not, and how the settings compare with KeePassXC. |
| [Building](docs/BUILDING.md) | Build and test the Mac app, the browser extension, the Windows and Linux app, and the Android app. |
| [Roadmap](docs/ROADMAP.md) | Ordered backlog; ticked items are shipped. |
| [Not planned](docs/NOT_PLANNED.md) | Ideas parked on purpose. |
| [Specs](docs/specs/) | Design specs: [MVP](docs/specs/2026-10-20-weakbox-mvp.md), [browser extension](docs/specs/2026-10-23-browser-extension.md), [desktop port](docs/specs/2026-10-31-desktop-port.md), [Android app](docs/superpowers/specs/2026-11-06-android-app-design.md), [Android edit and save](docs/superpowers/plans/2026-11-06-android-edit-save.md). |
| [Plans](docs/superpowers/plans/) | Implementation plans of past features. |

## AI disclosure

Oxkey was built by me together with Claude (Anthropic) as a pair-programming
partner. All code is reviewed and tested; the crypto and file format
layer relies on audited crates and is covered by tests, including KeePassXC
compatibility tests. It has not had an independent security audit.

## License

[GPL-3.0](LICENSE), Copyright (c) 2026 schmanyuel. Dependencies are MIT, Apache-2.0 or BSD licensed, plus MPL-2.0 for the unmodified UniFFI and the desktop app's unmodified transitive dependencies, and ISC for the desktop app's QR decoder (`rqrr`). Their license texts are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), which the app also ships (app menu > Third-Party Notices). The passphrase generator uses the [EFF large wordlist](https://www.eff.org/dice) (CC BY 3.0, Electronic Frontier Foundation), embedded unmodified as `core/src/eff_large_wordlist.txt`.
