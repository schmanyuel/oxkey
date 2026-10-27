# Mac Redesign Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Touch-ID-first unlock screen with the "Horizont" background, a sidebar with "All Entries", counts and name-based coloured group symbols, and website icons for all entries in one go (offered after every import).

**Architecture:** One new core method (`Vault::set_group_icon`). Everything else is SwiftUI on top of the existing `VaultSession` (single state owner): a sentinel selection id for "All Entries", a bulk favicon job that reuses `Favicon.fetch` and applies its results in one `mutate`, and a pure `GroupStyle` helper for group symbols and colours.

**Tech Stack:** Rust (`oxkey-core`, UniFFI), Swift 5 / SwiftUI, macOS 14, XCTest, XcodeGen via `make`.

**Spec:** `docs/superpowers/specs/2026-10-27-mac-redesign-design.md`

## Global Constraints

- macOS 14.0 deployment target: no `MeshGradient`, no macOS 15-only API.
- Format, crypto and edit logic only in `core/`; Swift only calls `Vault` methods.
- UI text in English, like the rest of the app.
- Group colours are never stored in the database; group icons are stored as KeePass built-in icons only.
- Website icons are fetched only after the user confirms (menu item or post-import prompt); entries with a non-default icon are never changed.
- After changing the core's exported API, run `make build` before touching Swift that uses it (regenerates the XCFramework and bindings).
- New Swift files need an XcodeGen regenerate; `make build` / `make test` do that.
- Branch `feat/design-polish`. Conventional Commits; the body explains user-visible behaviour. Do not push.
- After code changes: `graphify update .`

## Review Focus

- A database whose root group holds entries directly (KeePassXC's default layout): they must show under "All Entries", and unlocking must not select an invisible root row. → Task 3, `testAllEntriesIncludesRootEntriesAndSkipsRecycleBin`, `testUnlockOpensAllEntries`.
- Locking while the bulk icon download runs: nothing is written into the next session, progress clears. → Task 5, `testBulkIconDownloadStopsOnLock`.
- The user changes an entry's icon while its favicon is downloading: the user's icon stays. → Task 5, `testBulkIconDownloadSkipsEntriesChangedMeanwhile`.
- Two entries on the same site with different URLs (`https://github.com/login`, `http://github.com`): one fetch, both get the icon. → Task 5, `testBulkIconDownloadFetchesEachHostOnce`.
- Import of a file without any URLs: no pointless icon prompt. → Task 5, `testImportOffersIconsOnlyWithWebsites`.

---

### Task 1: Core `set_group_icon`

**Files:**
- Modify: `core/src/vault.rs` (next to `set_entry_icon`, ~line 447)
- Test: `core/tests/icons.rs`

**Interfaces:**
- Produces: `Vault::set_group_icon(&self, group_id: String, icon: EntryIcon) -> Result<(), VaultError>`, exported via UniFFI as `setGroupIcon(groupId:icon:)`.

- [ ] **Step 1: Write the failing tests** in `core/tests/icons.rs`, with its `temp_copy`, `open`, `builtin`, `all_groups` helpers:

```rust
#[test]
fn set_group_icon_survives_save() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let group = v.root().children[0].id.clone();
    v.set_group_icon(group.clone(), builtin(62)).unwrap();
    assert!(v.is_dirty());
    v.save().unwrap();
    let v = open(&path);
    let mut groups = vec![];
    all_groups(&v.root(), &mut groups);
    assert_eq!(groups.iter().find(|g| g.id == group).unwrap().icon, builtin(62));
}

#[test]
fn set_group_icon_rejects_bad_input() {
    let (_d, path) = temp_copy();
    let v = open(&path);
    let group = v.root().children[0].id.clone();
    assert!(matches!(v.set_group_icon(group.clone(), builtin(69)), Err(VaultError::InvalidOperation { .. })));
    assert!(matches!(
        v.set_group_icon(group, EntryIcon::Custom { id: BANK_ICON.into() }),
        Err(VaultError::InvalidOperation { .. })
    ));
    assert!(matches!(
        v.set_group_icon("00000000-0000-0000-0000-0000000000ff".into(), builtin(1)),
        Err(VaultError::NotFound { .. })
    ));
}
```

- [ ] **Step 2: Run, expect a compile failure** (`no method named set_group_icon`)

Run: `cargo test -p oxkey-core --test icons set_group_icon`

- [ ] **Step 3: Implement `set_group_icon` in `core/src/vault.rs`**

Exported method on `Vault` like `set_entry_icon`. Built-in index `< BUILTIN_ICON_COUNT` only; `Custom` is `InvalidOperation { message: "Groups can only use built-in icons." }`; an unknown group is `NotFound`. Setting the icon the group already has (compare via `icon_of(.., DEFAULT_GROUP_ICON)`) changes nothing and does not `touch`. Otherwise set it through `group_mut(..).track_changes().edit(..)` as `rename_group` does, then `st.touch()`.

- [ ] **Step 4: Run the tests, expect PASS**

Run: `cargo test -p oxkey-core --test icons`

- [ ] **Step 5: Rebuild bindings**

Run: `make build` — expected: succeeds; `setGroupIcon` appears in `apps/macos/OxkeyKit/Sources/OxkeyKit/Generated/`.

- [ ] **Step 6: Commit**

```bash
git add core/src/vault.rs core/tests/icons.rs
git commit -m "feat(core): set a group's built-in icon"
```

---

### Task 2: `GroupStyle`: symbol and colour from a group's name

**Files:**
- Create: `apps/macos/Oxkey/GroupStyle.swift`
- Test: `apps/macos/OxkeyTests/GroupStyleTests.swift`

**Interfaces:**
- Produces:
  - `enum GroupStyle`
  - `static func symbol(forName name: String) -> String` — SF Symbol name, `"folder"` when no keyword matches.
  - `static func colorIndex(forName name: String) -> Int` — in `0..<palette.count`.
  - `static func color(forName name: String) -> Color` — `palette[colorIndex(forName:)]`.
  - `static let palette: [Color]` — 8 colours, each a light/dark pair (`NSColor(name:dynamicProvider:)`).
  - `static func isFolder(_ icon: EntryIcon) -> Bool` — true for `.builtin(index: 48)` and `.builtin(index: 49)`.

- [ ] **Step 1: Write the failing tests**

```swift
import XCTest
import OxkeyKit
@testable import Oxkey

final class GroupStyleTests: XCTestCase {
    func testKeywordsInEnglishAndGerman() {
        XCTAssertEqual(GroupStyle.symbol(forName: "Work"), "briefcase")
        XCTAssertEqual(GroupStyle.symbol(forName: "Arbeit"), "briefcase")
        XCTAssertEqual(GroupStyle.symbol(forName: "Online Banking"), "building.columns")
        XCTAssertEqual(GroupStyle.symbol(forName: "Imported from Chrome"), "square.and.arrow.down")
        XCTAssertEqual(GroupStyle.symbol(forName: "privat"), "person")
    }

    func testWholeWordPrefixesOnly() {
        // "network" must not match "work"
        XCTAssertEqual(GroupStyle.symbol(forName: "Network"), "wifi")
        XCTAssertEqual(GroupStyle.symbol(forName: "Misc"), "folder")
    }

    /// FNV-1a 32-bit of the lowercased name: the same on every launch (unlike `hashValue`).
    func testColourIsStableAcrossLaunches() {
        XCTAssertEqual(GroupStyle.colorIndex(forName: "Work"), 0)      // fnv1a("work") = 1536741984
        XCTAssertEqual(GroupStyle.colorIndex(forName: "Banking"), 1)   // 3144023777
        XCTAssertEqual(GroupStyle.colorIndex(forName: "personal"), 5)  // 205118861
    }

    func testFolderIcons() {
        XCTAssertTrue(GroupStyle.isFolder(.builtin(index: 48)))
        XCTAssertTrue(GroupStyle.isFolder(.builtin(index: 49)))
        XCTAssertFalse(GroupStyle.isFolder(.builtin(index: 0)))
    }
}
```

- [ ] **Step 2: Run, expect failure** (`cannot find 'GroupStyle'`)

Run: `make build`, then `xcodebuild -project apps/macos/Oxkey.xcodeproj -scheme Oxkey -allowProvisioningUpdates -destination 'platform=macOS' -derivedDataPath target/xcode test -only-testing:OxkeyTests/GroupStyleTests`

- [ ] **Step 3: Implement `GroupStyle.swift`**

Matching: lowercase the name, split into words on non-alphanumerics, return the symbol of the first table row that has a keyword some word starts with (`hasPrefix`). Rows in this order:

| symbol | keywords |
|---|---|
| `briefcase` | work, arbeit, job, office, büro |
| `person` | personal, privat, private, persönlich |
| `building.columns` | bank, finance, finanzen, money, geld |
| `cart` | shop, einkauf |
| `envelope` | email, mail |
| `bubble.left.and.bubble.right` | social, chat, messenger |
| `chevron.left.forwardslash.chevron.right` | dev, code, github, programming |
| `server.rack` | server, hosting, cloud |
| `gamecontroller` | game, gaming, spiele |
| `airplane` | travel, reisen, urlaub |
| `house` | home, zuhause, haus, family, familie |
| `wifi` | wifi, wlan, network, netzwerk, router |
| `square.and.arrow.down` | import |

Palette, index 0…7 (dark-appearance values; light-appearance values a step darker so they keep about 3:1 contrast on the light sidebar): blue `#6AA8E0`, purple `#A18CE6`, green `#6CC492`, teal `#5EC4C4`, yellow `#E5B53A`, pink `#E07BB0`, red `#E07A6A`, orange `#E39A55`. `colorIndex = Int(fnv1a32(Array(name.lowercased().utf8)) % 8)`.

- [ ] **Step 4: Run the tests, expect PASS** (same command)

- [ ] **Step 5: Commit**

```bash
git add apps/macos/Oxkey/GroupStyle.swift apps/macos/OxkeyTests/GroupStyleTests.swift
git commit -m "feat(macos): pick a group symbol and colour from its name"
```

---

### Task 3: Session: "All Entries" and group icons

**Files:**
- Modify: `apps/macos/Oxkey/VaultSession.swift` (`load` ~line 225, `visibleEntries` ~368, `saveEntry` ~407, `reconcileSelection` ~580, `beginNewEntry` ~587; new methods next to `renameGroup`)
- Test: `apps/macos/OxkeyTests/VaultSessionTests.swift`

**Interfaces:**
- Consumes: `Vault.setGroupIcon(groupId:icon:)` (Task 1).
- Produces:
  - `static let allEntriesId = "oxkey.all-entries"` on `VaultSession`: the sidebar row's selection tag.
  - `var allEntries: [EntrySummary]`: every entry outside the recycle bin, sorted by title (`localizedStandardCompare`).
  - `var showsAllEntries: Bool`: `!isSearching && selectedGroupId == Self.allEntriesId`.
  - `func setGroupIcon(groupId: String, icon: EntryIcon) throws`

Behaviour changes:
- `visibleEntries` returns `allEntries` for the sentinel.
- `load` opens on `allEntriesId` and selects `visibleEntries.first` (replaces "first group with entries", since the root no longer has a sidebar row).
- `reconcileSelection` keeps the sentinel; a deleted group falls back to `allEntriesId` instead of the root.
- `beginNewEntry` with the sentinel creates the entry in the root group.
- `saveEntry` selects a new entry when it is in `visibleEntries` afterwards (covers both its group and All Entries).

- [ ] **Step 1: Write the failing tests.** Rename `testUnlockOpensFirstGroupWithEntries` to `testUnlockOpensAllEntries`, keep its setup, change the two asserts to:

```swift
XCTAssertEqual(session.selectedGroupId, VaultSession.allEntriesId)
XCTAssertEqual(session.selectedEntryId, id)
```

Add:

```swift
func testAllEntriesIncludesRootEntriesAndSkipsRecycleBin() async throws {
    let session = await unlocked(try tempCopy())
    let root = try XCTUnwrap(session.root)
    let inRoot = try session.saveEntry(groupId: root.id, draft: EntryDraft(
        id: nil, title: "Aaa Root", username: "", password: "", url: "", notes: ""))
    let doomed = try XCTUnwrap(session.allEntries.first { $0.id != inRoot })
    try session.deleteEntry(id: doomed.id)
    session.selectedGroupId = VaultSession.allEntriesId
    let titles = session.visibleEntries.map(\.title)
    XCTAssertTrue(session.visibleEntries.contains { $0.id == inRoot })
    XCTAssertFalse(session.visibleEntries.contains { $0.id == doomed.id })
    XCTAssertEqual(titles, titles.sorted { $0.localizedStandardCompare($1) == .orderedAscending })
}

func testNewEntryFromAllEntriesGoesToRootAndIsSelected() async throws {
    let session = await unlocked(try tempCopy())
    session.selectedGroupId = VaultSession.allEntriesId
    session.beginNewEntry()
    XCTAssertEqual(session.editor?.groupId, session.root?.id)
    let id = try session.saveEntry(groupId: try XCTUnwrap(session.editor?.groupId), draft: EntryDraft(
        id: nil, title: "New", username: "", password: "", url: "", notes: ""))
    XCTAssertEqual(session.selectedEntryId, id)
    XCTAssertEqual(session.selectedGroupId, VaultSession.allEntriesId)
}

func testDeletedGroupFallsBackToAllEntries() async throws {
    let session = await unlocked(try tempCopy())
    let group = try session.createGroup(parentId: try XCTUnwrap(session.root?.id), name: "Temp")
    session.selectedGroupId = group
    try session.deleteGroup(id: group)
    XCTAssertEqual(session.selectedGroupId, VaultSession.allEntriesId)
}

func testSetGroupIcon() async throws {
    let session = await unlocked(try tempCopy())
    let group = try XCTUnwrap(session.root?.children.first?.id)
    try session.setGroupIcon(groupId: group, icon: .builtin(index: 62))
    XCTAssertEqual(session.root?.find(group)?.icon, .builtin(index: 62))
    XCTAssertTrue(session.isDirty)
}
```

Where `testGroupEditsAndSelectionFollowTree` expects the root as the fallback selection, expect `VaultSession.allEntriesId`.

- [ ] **Step 2: Run, expect failures** (`allEntriesId` missing)

Run: `xcodebuild -project apps/macos/Oxkey.xcodeproj -scheme Oxkey -allowProvisioningUpdates -destination 'platform=macOS' -derivedDataPath target/xcode test -only-testing:OxkeyTests/VaultSessionTests`

- [ ] **Step 3: Implement the interface and behaviour changes above**

`allEntries` walks `root`, skipping the subtree at `recycleBinId`. `setGroupIcon` is `try mutate { try $0.setGroupIcon(groupId: groupId, icon: icon) }`. Remove `GroupNode.firstWithEntries` if nothing else uses it.

- [ ] **Step 4: Run the tests, expect PASS** (same command)

- [ ] **Step 5: Commit**

```bash
git add apps/macos/Oxkey/VaultSession.swift apps/macos/OxkeyTests/VaultSessionTests.swift
git commit -m "feat(macos): All Entries view, opened after unlock"
```

---

### Task 4: Sidebar UI

**Files:**
- Modify: `apps/macos/Oxkey/BrowserView.swift` (`GroupTree`, `GroupLabel`, sidebar `List`, `title`, `groupMenu`, entry list group names)
- Modify: `apps/macos/Oxkey/EntryIconView.swift` (`IconPickerView`)

**Interfaces:**
- Consumes: `GroupStyle` (Task 2); `VaultSession.allEntriesId`, `allEntries`, `showsAllEntries`, `setGroupIcon` (Task 3).
- Produces: `IconPickerView(current:url:allowsImages:choose:)` with `allowsImages: Bool = true`; `false` hides "Choose Image…" and "Download Favicon".

Layout (spec §2):
- First row: `Label("All Entries", systemImage: "square.stack")`, icon in the accent colour, `.badge(session.allEntries.count)`, `.tag(VaultSession.allEntriesId)`.
- `Section(root.name)` with `GroupTree`s of `root.children`; the section header gets `groupMenu(root, isRoot: true)` as its context menu. Expansion via `expanded` keeps working for nested groups.
- Group rows: `.badge(group.totalEntryCount)`; the recycle bin has no badge.
- `GroupLabel` icon: recycle bin → `trash`, secondary colour. `GroupStyle.isFolder(group.icon)` → `Image(systemName: GroupStyle.symbol(forName: group.name))`. Other built-in → `EntryIconView(icon:)`. Both built-in cases tinted `GroupStyle.color(forName: group.name)`; custom images untinted.
- Selection highlight neutral grey, with or without sidebar focus (the user chose this over orange). Try `.tint(Color(nsColor: .unemphasizedSelectedContentBackgroundColor))` on the sidebar `List` first; if the system still draws the accent colour while focused, draw the selected row's background yourself (`listRowBackground` driven by the selection).
- Group context menu: "Change Icon…" (not on the recycle bin) opens a sheet with `IconPickerView(current: group.icon, url: "", allowsImages: false)`; a choice calls `session.setGroupIcon` and closes the sheet; the sheet has a Cancel button.
- Window `title`: "All Entries" for the sentinel.
- Entry rows show their group name (as for search results) when `session.isSearching || session.showsAllEntries`.

- [ ] **Step 1: Implement the layout above**

- [ ] **Step 2: Build and run**

Run: `make install` — expected: the app launches.

- [ ] **Step 3: Check in the running app, dark and light appearance**

All Entries first and selected after unlock; root name as section header; counts right-aligned; groups named Work/Personal/Banking show briefcase/person/columns in different colours; recycle bin grey without a count; selection grey with the sidebar focused and unfocused; "Change Icon…" sets the star (62) and it is still there after lock and unlock; choosing the folder icon (48) brings back the name symbol.

- [ ] **Step 4: Run all tests**

Run: `make test` — expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add apps/macos/Oxkey/BrowserView.swift apps/macos/Oxkey/EntryIconView.swift
git commit -m "feat(macos): sidebar with All Entries, counts and coloured group symbols"
```

---

### Task 5: Session: bulk website icons

**Files:**
- Modify: `apps/macos/Oxkey/VaultSession.swift` (next to `downloadIconIfDefault`; `importCSV`; `lock`)
- Test: `apps/macos/OxkeyTests/VaultSessionTests.swift`

**Interfaces:**
- Produces:
  - `enum IconScope: Equatable { case database, group(String) }`
  - `struct IconProgress: Equatable { var done: Int; var total: Int }` (counts hosts)
  - `var iconOffer: IconScope?`: set by the File menu and by `importCSV`; the UI asks, then calls `downloadIcons(_:)` or clears it.
  - `func iconCandidates(_ scope: IconScope) -> [String: [String]]`: lowercased host → entry ids, for entries in the scope, outside the recycle bin, with `icon == .builtin(index: 0)` and `Favicon.siteURL(url) != nil`.
  - `func downloadIcons(_ scope: IconScope)`: starts the job; no-op while one runs.
  - `func cancelIconDownload()`
  - `private(set) var iconProgress: IconProgress?`: non-nil while running.
  - `var iconSummary: String?`: set when the job finishes (not when cancelled); the UI shows and clears it.
  - `@ObservationIgnored private(set) var bulkIconDownload: Task<Void, Never>?`: tests await it.

Behaviour:
- Ignores `Preferences.downloadIcons` (the user started it).
- One `fetchFavicon` per host, at most 4 at a time (`withTaskGroup`, start the next when one finishes); `iconProgress.done` +1 per finished host.
- Results are applied in one `mutate`: for each entry, re-check via `vault.entry(id:)` that it still has the default icon and the URL text seen when collecting, then `vault.setEntryIconImage(entryId:png:)`. No `mutate` when nothing is left to apply.
- A bumped `attempt` (lock, reopen) or cancellation: apply nothing, clear `iconProgress`, no summary. `lock()` calls `cancelIconDownload()`.
- Summary: `"\(n) \(n == 1 ? "icon" : "icons") downloaded."`, and when hosts failed `"\(n) … downloaded, \(m) \(m == 1 ? "site" : "sites") had none."` (`n` = entries changed, `m` = hosts without icon).
- `importCSV` sets `iconOffer = .group(result.groupId)` when `iconCandidates(.group(result.groupId))` is non-empty.

- [ ] **Step 1: Write the failing tests.** Use `tempCopy`, `testDefaults`, `samplePNG`; the `fetchFavicon` stub records hosts in an actor and, where a test needs it, waits on an `AsyncStream`/continuation the test resumes.

- `testBulkIconDownloadFetchesEachHostOnce`: entries `https://github.com/login` and `http://github.com` (default icon) and `https://example.org` with `.builtin(index: 19)`. `iconCandidates(.database)["github.com"]?.count == 2`, no `"example.org"` key. After `downloadIcons(.database)` and `await bulkIconDownload?.value`: one fetch; both GitHub entries `.custom` with the same id; example.org still `.builtin(index: 19)`; `iconSummary == "2 icons downloaded."`; `isDirty`; `iconProgress == nil`.
- `testBulkIconDownloadIgnoresTheAutoDownloadSetting`: `Preferences.downloadIcons` false, the fetch still happens.
- `testBulkIconDownloadReportsSitesWithoutIcon`: the stub throws `Favicon.NotFound(host:)` for `nothing.example` → `iconSummary == "1 icon downloaded, 1 site had none."`.
- `testBulkIconDownloadSkipsEntriesChangedMeanwhile`: the stub waits until the test set the entry to `.builtin(index: 19)`, then returns the PNG → icon stays `.builtin(index: 19)`.
- `testBulkIconDownloadStopsOnLock`: the stub waits; `session.lock()`; resume; await the task → `iconProgress == nil`, `iconSummary == nil`; unlocked again, the entry still has the default icon.
- `testGroupScopeOnlyCoversThatGroup`: entries with URLs in groups A and B → `iconCandidates(.group(A))` contains only A's entry ids.
- `testImportOffersIconsOnlyWithWebsites`: a CSV with a URL column → `iconOffer == .group(result.groupId)`; a CSV without URLs → `iconOffer == nil`.

- [ ] **Step 2: Run, expect failures** (`IconScope` missing)

Run: the `xcodebuild … -only-testing:OxkeyTests/VaultSessionTests` command from Task 3.

- [ ] **Step 3: Implement the interface and behaviour above**

- [ ] **Step 4: Run the tests, expect PASS**

- [ ] **Step 5: Commit**

```bash
git add apps/macos/Oxkey/VaultSession.swift apps/macos/OxkeyTests/VaultSessionTests.swift
git commit -m "feat(macos): download website icons for all entries at once"
```

---

### Task 6: Bulk icons UI

**Files:**
- Modify: `apps/macos/Oxkey/OxkeyApp.swift` (File menu after "Import…"; `SessionDialogs`)
- Modify: `apps/macos/Oxkey/BrowserView.swift` (entry list context menu, toolbar)

**Interfaces:**
- Consumes: `iconOffer`, `iconCandidates(_:)`, `downloadIcons(_:)`, `cancelIconDownload()`, `iconProgress`, `iconSummary` (Task 5).

- [ ] **Step 1: Implement**

- File menu: `Button("Download Website Icons…") { session.iconOffer = .database }`, disabled unless unlocked, with no editor open and `iconProgress == nil`.
- Entry list context menu: the same item after a divider.
- `SessionDialogs`: an alert while `iconOffer != nil`. n = number of entry ids in `iconCandidates(offer)`. Title `"Download website icons for \(n) entries?"` (`"1 entry"` for one). Message: `"Oxkey contacts each website once to fetch its icon. Entries that already have an icon are not changed."` Buttons "Download" (calls `downloadIcons` with the scope captured when the alert was shown, like `pendingAction`) and "Not Now" (cancel role). With n == 0: title `"No entries need a website icon."`, only "OK".
- A second alert while `iconSummary != nil`: title "Website Icons", message the summary, "OK" clears it.
- Toolbar in `BrowserView`, only while `iconProgress != nil`: a small determinate `ProgressView(value:total:)`, the text `"Icons \(done)/\(total)"`, and an `xmark.circle` button with help "Stop Downloading Icons" calling `cancelIconDownload()`.

- [ ] **Step 2: Build, run and check**

Run: `make install`. Import a CSV with three URLs (github.com, example.org, nothing.invalid): the prompt appears right after the import; "Download" shows progress in the toolbar, then the summary; entries show favicons. File > Download Website Icons… asks with the right count; "Not Now" does nothing. Lock during a download: no alert, nothing changed.

- [ ] **Step 3: Run all tests**

Run: `make test` — expected: all pass.

- [ ] **Step 4: Commit**

```bash
git add apps/macos/Oxkey/OxkeyApp.swift apps/macos/Oxkey/BrowserView.swift
git commit -m "feat(macos): offer website icons after import and from the File menu"
```

---

### Task 7: Unlock screen redesign

**Files:**
- Modify: `apps/macos/Oxkey/UnlockView.swift`
- Modify: `apps/macos/Oxkey/OxkeyApp.swift` (dark window appearance while not unlocked, e.g. in `WindowGuard`)

**Interfaces:**
- Consumes: existing `session.unlockWithTouchID(fileURL:)`, `unlock(…)`, `create(…)`, `hasTouchID(for:)`, `TouchIDStore.isAvailable`, `offerTouchIDAtLaunch()`. No session changes.

Values (spec §1 fixes the layout):
- `HorizonBackground` (private view in `UnlockView.swift`): base `#0E0E10`; top radial glow `#F08A4B` at 0.30 opacity, centre (0.5, 0.0), end radius about 60 % of the width; bottom glow same colour at 0.10, centre (0.5, 1.1). The top centre drifts ±4 % horizontally over 10 s, `easeInOut`, autoreversing, forever; still with `accessibilityReduceMotion`. `.ignoresSafeArea()` so it fills the titlebar area.
- Always dark: `.environment(\.colorScheme, .dark)` on the unlock view; the window's `appearance` is `NSAppearance(named: .darkAqua)` while `session.state != .unlocked` and `nil` once unlocked, so the titlebar stays readable in light mode.
- Column width 280 pt. Database name `.system(size: 28, weight: .bold)`. Chip: capsule, white 8 % fill, `.caption`, `"\(file name) · Change"` (opens the database chooser). Without a database: title "Oxkey", chip "Choose Database…".
- Touch ID button: 56 pt circle, white 7 % fill, 1 pt white 18 % border, halo `shadow(color: #F08A4B at 0.25, radius: 14)`, `Image(systemName: "touchid")` 28 pt in the accent colour; caption "Unlock with Touch ID" 8 pt below. Accessibility label "Unlock with Touch ID". Disabled while unlocking.
- "or" divider: two white 12 % hairlines around `.caption` "or", 220 pt wide. Only with the Touch ID button.
- Password field: 36 pt high, corner radius 10, white 7 % fill, white 14 % border (accent, 2 pt, when focused), plain `SecureField`, trailing 26 pt square accent button with `arrow.right` (accessibility label "Unlock", in create mode "Create Database"), which shows a small `ProgressView` while unlocking. Return submits (`.onSubmit`, and `.keyboardShortcut(.defaultAction)` on the arrow).
- Create mode: same column, title "New Database", chip with the new file name, a second field "Repeat master password"; no Touch ID button or divider.
- "Unlock with Touch ID next time" toggle below the fields, only when `TouchIDStore.isAvailable` and no Touch ID button is shown (create mode included).
- Errors below the field as now. On a new `session.errorMessage`, shake the field: x offset keyframes 0, -8, 8, -5, 5, 0 over 0.35 s; none with Reduce Motion.
- Bottom links, `.caption`, secondary: "Key File…" (or the key file's name with a clear button), "·", "New Database…" (in create mode "Open Existing Database Instead"). Same actions as today.
- Focus: the password field when no Touch ID button is shown; otherwise none (the launch prompt is already up).
- Remove `FieldBox` and `fileRow` once unused.

- [ ] **Step 1: Implement**

- [ ] **Step 2: Build, run and check**

Run: `make install`. Check in both system appearances: with Touch ID set up (button, "or", field); without (field focused, toggle below); wrong password (message, shake); Reduce Motion on (no drift, no shake); create mode; key file chosen and cleared; titlebar readable in light mode; after unlock the browser window follows the system appearance again.

- [ ] **Step 3: Run all tests**

Run: `make test` — expected: all pass.

- [ ] **Step 4: Commit**

```bash
git add apps/macos/Oxkey/UnlockView.swift apps/macos/Oxkey/OxkeyApp.swift
git commit -m "feat(macos): Touch ID first unlock screen on a dark horizon"
```

---

### Task 8: Docs and wrap-up

**Files:**
- Modify: `README.md` (Features), `docs/ROADMAP.md` (Mac app section)

- [ ] **Step 1: Update `README.md` Features**

- "Browse groups and entries…" line: unlocking opens "All Entries" (everything outside the recycle bin, sorted by title, each with its group) with the first entry selected; the sidebar shows entry counts.
- Icons line: groups with the standard folder icon get a symbol and colour from their name (English and German keywords); "Change Icon…" on a group stores a built-in icon in the database. "Download Website Icons…" (File menu, entry list) fetches favicons for every entry with the default icon after asking; Oxkey offers it after each import.
- New line: the unlock screen puts Touch ID first and stays dark in both appearances.

- [ ] **Step 2: In `docs/ROADMAP.md`, under "Mac app", after "Tags, custom icons, favicons", add:**

```markdown
- [x] Redesign: Touch ID first unlock screen, All Entries with counts, coloured group symbols,
  website icons for all entries (offered after import)
```

- [ ] **Step 3: Full verification**

Run: `make test && make build` — expected: both succeed. Then `graphify update .`

- [ ] **Step 4: Commit**

```bash
git add README.md docs/ROADMAP.md
git commit -m "docs: redesign in features and roadmap"
```
