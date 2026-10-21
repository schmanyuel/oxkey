# Quick Search Shortcut, Tags, Icons, Favicons — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task.

**Goal:** Three roadmap items for the Mac app: a configurable Quick Search shortcut; tags (show, edit, search by click); entry icons (KeePass built-in icons and custom images, shown in lists and detail, chosen in the editor) including downloading a site's favicon on request.

**Architecture:** As in `CLAUDE.md`: format and edit logic in the Rust core (`core/src/vault.rs`, records in `core/src/model.rs`, exported with UniFFI), Swift calls `Vault` through `VaultSession` (`apps/macos/Weakbox/VaultSession.swift`). Networking (favicon download) and image conversion live in Swift, the core only stores and validates PNG bytes.

**Spec:** `docs/ROADMAP.md` items "Configurable Quick Search shortcut (fixed to Shift+Cmd+Space for now)" and "Tags, custom icons, favicons"; product rules in `CLAUDE.md` and `docs/specs/2026-10-20-weakbox-mvp.md`.

## Global Constraints

- Read `CLAUDE.md` first. Clean-room: never open Strongbox, MacPass, KeePassium or KeePassXC source code; use Apple docs, docs.rs and the local `keepass` crate source in `~/.cargo/registry/src/*/keepass-0.17.0` (MIT).
- No new dependencies (Rust or Swift).
- Format/edit logic only in `core/`. Swift never parses KDBX.
- Every tracked entry change in the core must go through the existing helpers so history stays oldest-first: use `snapshot_into_history(&mut db, eid)` (it calls `move_snapshot_last`), then `st.touch()`.
- New FFI record fields that Swift never constructs need no default. New `EntryDraft` fields must be `Option<…>` with `#[uniffi(default = None)]`, where `None` means "leave as it is" (same pattern as `custom_fields`).
- Match the surrounding style: short doc comments that explain why, no comment noise, English UI strings, US spelling.
- Tests: `cargo test -p weakbox-core` (core), `make test` (core + Swift package + app). `make test` also regenerates bindings and the Xcode project. KeePassXC compatibility tests are `#[ignore]` and run with `KEEPASSXC_CLI=/Applications/KeePassXC.app/Contents/MacOS/keepassxc-cli cargo test -p weakbox-core -- --include-ignored` (KeePassXC is installed on this machine).
- Commit on the current branch `feat/tags-icons-shortcut`, Conventional Commits, body explains user-visible behavior, ending with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never push, never merge.
- Each task updates `README.md` (Features list) and ticks/adjusts its line in `docs/ROADMAP.md` when it completes a user-visible item.
- A PreToolUse hook ("Fact-Forcing Gate") may block the first Bash/Edit/Write per file and ask for facts (callers, affected API, data schema, the user's instruction). Answer briefly in one message and retry the same call. The user's instruction for this work is: "ja beides, lets go" (configurable Quick Search shortcut, then tags, custom icons, favicons), built with subagent-driven development.

### Task 1: Configurable Quick Search shortcut (Swift only)

Files: `apps/macos/Weakbox/QuickSearch.swift`, `apps/macos/Weakbox/SettingsView.swift`, new tests in `apps/macos/WeakboxTests/` (new file `QuickSearchShortcutTests.swift` is fine), `README.md`, `docs/ROADMAP.md`.

Today `QuickSearch.updateHotKey()` registers `kVK_Space` with `cmdKey | shiftKey` via Carbon `RegisterEventHotKey`, `QuickSearch.shortcutLabel` is the constant "⇧⌘Space", and `updateHotKey` only reacts to the on/off setting.

Requirements:
- A value type `Shortcut` (in `QuickSearch.swift`) with `keyCode: UInt32` (Carbon virtual key code) and `modifiers: UInt32` (Carbon flags `cmdKey`, `shiftKey`, `optionKey`, `controlKey`), `static let standard` = Space + Shift + Command, a computed `label: String` in macOS menu order ⌃⌥⇧⌘ followed by the key name (Space → "Space", Return → "↩", Tab → "⇥", Delete → "⌫", Escape → "⎋", arrows → "←→↑↓", F1–F12 → "F1"…, letters/digits/punctuation uppercase as typed on a US layout via a key-code table for the ANSI keys), and an initializer from an `NSEvent` keyDown that returns nil unless at least one of Command, Control or Option is held (Shift alone is not enough).
- Persist in `UserDefaults`: new `Preferences` keys `quickSearchKeyCode` (Int) and `quickSearchModifiers` (Int), registered with the standard shortcut's values in `Preferences.register(in:)`.
- `updateHotKey()` re-registers whenever the stored shortcut changes (not only on/off), unregistering the old one first. `shortcutTaken` stays the "already used by another app" signal for the current shortcut.
- `shortcutLabel` becomes the current shortcut's label (instance or static reading defaults, whichever fits the call sites; update all call sites and the comments that say ⇧⌘Space).
- Settings: in the Quick Search section, next to the toggle, a recorder button showing the current label; clicking it shows "Type shortcut…" and captures the next keyDown with `NSEvent.addLocalMonitorForEvents`; Escape cancels; a key without Command/Control/Option is ignored (keep waiting); a "Reset" button restores the standard shortcut. Remove the monitor when recording ends or the view disappears.
- Tests: `label` for the standard shortcut is "⇧⌘Space", for Control+Option+K "⌃⌥K", for Command+F5 "⌘F5"; a stored custom shortcut is read back after `Preferences.register` (use a throwaway `UserDefaults(suiteName:)` as the existing tests do with `testDefaults()`).
- README: replace "Shift+Cmd+Space" in the Quick Search feature line with "Shift+Cmd+Space (changeable in Settings)". ROADMAP: tick "Configurable Quick Search shortcut" and drop "(fixed to Shift+Cmd+Space for now)".

### Task 2: Core — tags

Files: `core/src/model.rs`, `core/src/vault.rs`, tests in `core/tests/edit.rs` (or a new `core/tests/tags.rs`).

- `EntryDetail` gets `tags: Vec<String>` (entry order). `EntryDraft` gets `tags: Option<Vec<String>>` with `#[uniffi(default = None)]`; `None` keeps the entry's tags.
- On save (`save_entry`, both create and update) a `Some(list)` is normalized: each item split on `,` and `;` (KeePass separators), trimmed, empties dropped, duplicates dropped case-insensitively keeping the first spelling and order.
- `unchanged()` must treat a draft whose normalized tags equal the entry's tags as unchanged (no history snapshot for a no-op edit).
- Existing call sites that build `EntryDraft` in Rust tests/code compile with the new field (`tags: None` where needed). Swift call sites: the generated initializer has a default, so none need to change.
- Tests: create with tags `["Work", " finance ; Bank", "work", ""]` gives `["Work", "finance", "Bank"]`; update with `None` keeps tags; update with `Some(vec![])` clears them; a no-op update (same tags) adds no history entry; tags survive save and reopen; `search` finds the entry by a tag (already implemented, assert it still works).

### Task 3: Mac app — tags

Files: `apps/macos/Weakbox/EntryEditorView.swift`, `apps/macos/Weakbox/EntryDetailView.swift`, `apps/macos/WeakboxTests/VaultSessionTests.swift`, `README.md`.

- Editor: a "Tags" text field below URL, comma-separated, prefilled from `entry.tags.joined(separator: ", ")`; passed to the draft as `tags: [text]` (the core splits and normalizes).
- Detail view: below the title, the tags as small capsule chips (`.quaternary` background like the field boxes); hidden when there are none. Clicking a chip sets `session.searchText` to the tag, which shows matching entries (search already covers tags).
- Test in `VaultSessionTests`: save an entry with tags "a, b" through `session.saveEntry`, read back `["a", "b"]`; setting `searchText` to "a" lists the entry.
- README: add tags to the "Create, edit and delete entries…" line (e.g. "…including custom fields (…) and tags").

### Task 4: Core — entry and group icons

Files: `core/src/model.rs`, `core/src/vault.rs`, `core/src/lib.rs`, new `core/tests/icons.rs`.

The `keepass` crate API (read its source): `Icon::{BuiltIn(usize), Custom(CustomIconId)}`; entries and groups have `icon()`, `set_icon_builtin`, `set_icon_custom(id)`, `set_icon_custom_new(data)`; the database has `custom_icon(id)` and `iter_all_custom_icons()`; `CustomIconId::from_uuid` is not public, so look a custom icon up by iterating `iter_all_custom_icons()` and comparing `id().uuid()`. `set_icon_none` only drops references, it never deletes icon data.

- New FFI enum `EntryIcon { Builtin { index: u32 }, Custom { id: String } }` (id = lowercase hyphenated UUID). `EntrySummary`, `EntryDetail` and `GroupNode` get `icon: EntryIcon`. Missing icon → `Builtin { index: 0 }` for entries, `Builtin { index: 48 }` for groups (KeePass defaults: key, folder).
- `Vault::custom_icon(id: String) -> Result<Vec<u8>, VaultError>`: the image bytes; `NotFound` for an unknown id.
- `Vault::set_entry_icon(entry_id: String, icon: EntryIcon) -> Result<(), VaultError>`: `Builtin` index must be `0..=68` (KeePass has 69 built-in icons) else `InvalidOperation`; `Custom` id must exist else `NotFound`. Snapshot into history first (see Global Constraints), then set, then `touch`. Setting the icon the entry already has is a no-op (no snapshot, not dirty).
- `Vault::set_entry_icon_image(entry_id: String, png: Vec<u8>) -> Result<String, VaultError>`: returns the custom icon id. Validates the 8-byte PNG signature (`89 50 4E 47 0D 0A 1A 0A`) and a size limit of 256 KiB (`InvalidOperation` otherwise; message for the UI e.g. "The icon must be a PNG image of at most 256 KB."). If a custom icon with identical bytes already exists, reuse it (`set_icon_custom`) instead of adding a duplicate; else `set_icon_custom_new`. History snapshot as above.
- Tests (`core/tests/icons.rs`, temp copies of `kdbx4-password.kdbx`; "Bank Login" `00000000-0000-0000-0000-000000000012` already has a custom icon `AAAAAAAAAAAAAAAAAAAAIA==` in `tests/fixtures/fixture.xml`):
  - root/summary/detail report `Builtin{0}` for plain entries, `Custom{…}` for Bank Login, and `custom_icon` returns its bytes; groups report a builtin icon.
  - `set_entry_icon(Builtin{19})` changes the icon, adds one history version, marks dirty; repeating it is a no-op; index 69 is `InvalidOperation`; unknown custom id is `NotFound`.
  - `set_entry_icon_image` with a tiny valid PNG (build it in the test: a hard-coded 1×1 PNG byte array is fine) sets a custom icon; doing it again with the same bytes on another entry returns the same id and does not add a second icon; non-PNG bytes and > 256 KiB are rejected; the icon survives save and reopen.
  - `#[ignore = "needs KEEPASSXC_CLI"]` test: after setting a builtin and a custom icon and saving, `keepassxc-cli export --format xml` succeeds and contains `<IconID>19</IconID>` (pattern from `core/tests/history.rs::keepassxc_sees_history_oldest_first`).

### Task 5: Mac app — show and choose icons

Files: new `apps/macos/Weakbox/EntryIconView.swift`, `apps/macos/Weakbox/BrowserView.swift`, `apps/macos/Weakbox/EntryDetailView.swift`, `apps/macos/Weakbox/EntryEditorView.swift`, `apps/macos/Weakbox/QuickSearch.swift` (result rows), `apps/macos/Weakbox/VaultSession.swift`, tests in `VaultSessionTests.swift`.

- `EntryIconView(icon: EntryIcon, size: CGFloat)`: built-in icons map to SF Symbols through a table of all 69 KeePass built-in icons (index → symbol; KeePass names for orientation: 0 Key, 1 World, 2 Warning, 3 NetworkServer, 4 MarkedDirectory, 5 UserCommunication, 6 Parts, 7 Notepad, 8 WorldSocket, 9 Identity, 10 PaperReady, 11 Digicam, 12 IRCommunication, 13 MultiKeys, 14 Energy, 15 Scanner, 16 WorldStar, 17 CDRom, 18 Monitor, 19 EMail, 20 Configuration, 21 ClipboardReady, 22 PaperNew, 23 Screen, 24 EnergyCareful, 25 EMailBox, 26 Disk, 27 Drive, 28 PaperQ, 29 TerminalEncrypted, 30 Console, 31 Printer, 32 ProgramIcons, 33 Run, 34 Settings, 35 WorldComputer, 36 Archive, 37 Homebanking, 38 DriveWindows, 39 Clock, 40 EMailSearch, 41 PaperFlag, 42 Memory, 43 TrashBin, 44 Note, 45 Expired, 46 Info, 47 Package, 48 Folder, 49 FolderOpen, 50 FolderPackage, 51 LockOpen, 52 PaperLocked, 53 Checked, 54 Pen, 55 Thumbnail, 56 Book, 57 List, 58 UserKey, 59 Tool, 60 Home, 61 Star, 62 Tux, 63 Feather, 64 Apple, 65 Wiki, 66 Money, 67 Certificate, 68 BlackBerry; pick the closest SF Symbol available on macOS 14, fallback "key"). Custom icons render the PNG via `NSImage(data:)`, with the bytes from a cache in `VaultSession` (`func iconImage(id:) -> NSImage?`, dictionary keyed by id, cleared in `lock()`).
- Show the icon: entry list rows and search results (BrowserView), sidebar groups (instead of the plain folder symbol; keep the recycle bin's trash symbol), detail view header next to the title, Quick Search rows. Watch `BrowserView.body` size: the compiler already timed out once there; put new view code in small subviews.
- Editor: an icon button at the top left of the form opens a popover with a grid of the 69 built-in icons and "Choose Image…" (NSOpenPanel for images; convert any image to a 64×64 PNG in Swift — `NSImage` → `NSBitmapImageRep` → `.png`; scale down preserving aspect ratio, transparent padding). The choice applies on Save of the editor (call `session.setEntryIcon` / `session.setEntryIconImage` after `saveEntry` succeeded; for a new entry use the returned id). Add those two session methods via `mutate`.
- Tests: `setEntryIcon(.builtin(index: 19))` then `entry(id:)?.icon` matches; `setEntryIconImage` with PNG data from a generated `NSImage` returns an id and `iconImage(id:)` is non-nil; after `lock()` the cache is empty.
- README: one feature line about icons.

### Task 6: Mac app — download favicon

Files: new `apps/macos/Weakbox/Favicon.swift`, `apps/macos/Weakbox/EntryEditorView.swift` (icon popover), new tests `apps/macos/WeakboxTests/FaviconTests.swift`, `README.md`, `docs/ROADMAP.md`.

- In the icon popover, "Download Favicon" (enabled when the URL field has an http(s) URL). Only on this click does Weakbox contact the site; say so in the button's help text ("Contacts the website to fetch its icon").
- `Favicon.fetch(for url: URL) async throws -> Data` (PNG 64×64, via the Task 5 conversion helper): `URLSession(configuration: .ephemeral)`, 10 s timeout, https only (upgrade http to https), a plain Safari-like User-Agent. Order: fetch the page at the URL's origin (`https://host/`), parse `<link rel="…icon…" href="…">` candidates (rel containing `icon`, including `apple-touch-icon`; prefer the largest `sizes`, then apple-touch-icon, then any), resolve relative to the page URL; fall back to `https://host/favicon.ico`. Response must be 2xx and decode as an image (`NSImage(data:)`); max 1 MB read.
- Keep the HTML parsing a pure static function (`Favicon.iconLinks(html: String, base: URL) -> [URL]`, ordered best first) so it is tested without network.
- Errors show in the popover as text ("No icon found for example.org").
- Tests (no network): `iconLinks` handles `rel="icon"`, `rel="shortcut icon"`, `rel="apple-touch-icon"` with `sizes="180x180"` ranked first, single quotes, relative and protocol-relative hrefs, and ignores `rel="stylesheet"`.
- README: mention "download a website's favicon on request". ROADMAP: tick "Tags, custom icons, favicons".
