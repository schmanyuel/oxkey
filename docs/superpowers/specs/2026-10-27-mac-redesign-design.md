# Mac app redesign: unlock screen, sidebar, bulk website icons

Date: 2026-10-27. Branch: `feat/design-polish`.

## Why

The app should feel useful and high-end, in the league of 1Password or heylogin. Two things hold it
back today: the unlock screen looks like a plain form, and the sidebar repeats the same grey folder
symbol for every group, so the groups are hard to tell apart. After an import, every entry also
shows the same letter tile, because icons are only fetched when a single entry is saved.

The user finds entries mostly through search. Groups stay: they are useful, they just need to look
distinct.

## Goals

1. An unlock screen with its own identity, built around Touch ID, the way the user unlocks most often.
2. A sidebar where each group is recognisable at a glance, with an "All Entries" view.
3. Website icons for all entries in one go, offered right after an import.

## Non-goals

- The entry list and detail view keep their current layout ("looks good otherwise").
- No group colours stored in the database. KDBX has no group colour field.
- No favourites, tag view or other new sidebar sections.

## Anti-goals

- Unlocking must not get slower or need more clicks than today. Password + Return must still work
  without the mouse.
- Nothing may change a user's own icons: the bulk download touches only entries with the default icon.
- No network access the user did not ask for. The bulk download runs only when the user starts it
  (menu item or the post-import prompt).
- No format, crypto or edit logic in Swift (CLAUDE.md rule). The one core change goes in `core/`.

## 1. Unlock screen (`UnlockView.swift`)

Decided with the user: layout "C" (one centred column, little chrome), background "Horizont",
Touch ID as the main control.

**Background "Horizont".** Near-black (about `#0E0E10`), a soft orange glow (the app accent, about
`#F08A4B` at ~30 % opacity) from the top centre fading out by mid-window, and a much fainter orange
glow from the bottom edge (~10 %). It drifts slowly (the glow centres move a few percent over
~10 s, ease-in-out, repeating) and stays still with Reduce Motion on. The deployment target is
macOS 14, so this is animated `RadialGradient`s, not `MeshGradient` (macOS 15).
The unlock screen stays dark in light mode too: it is a brand surface. *(Assistant's call.)*

**Column, top to bottom:**

1. The database's name in large bold type (file name without `.kdbx`, e.g. "Demo"). With no
   database chosen yet: "Oxkey" and a "Choose Database…" button in place of the chip.
2. A capsule chip with the file name and "Change", which opens the same database chooser as today's
   file row.
3. **Touch ID button**, only when `hasTouchID` is true for the chosen file: a circular button of
   about 56 pt (the user found 74 pt too big), translucent white fill, thin light border, a soft
   orange halo, the `touchid` SF Symbol in the accent colour, and "Unlock with Touch ID" below it.
   Click calls the existing `unlockWithTouchID`. The existing Touch ID prompt at launch stays.
4. A thin divider with "or", only when the Touch ID button is shown.
5. The master password field: one wide rounded field with a square accent-coloured arrow button at
   its right end that submits. Return also submits. Without Touch ID set up, this field is the
   first control and has focus.
6. Below the field, only when Touch ID is not set up: the existing "Unlock with Touch ID next time"
   toggle.
7. Small secondary links at the bottom: "Key File…" (shows the chosen file name with a clear button
   once set, as today) and "New Database…".

The create-database mode (new password + repeat) uses the same background and column, with the
Touch ID button hidden and the existing fields, toggle and texts.

Errors (wrong password etc.) appear under the password field as today. A wrong password shakes the
field briefly, skipped with Reduce Motion. *(Assistant's call.)*

Accessibility: the Touch ID button and the arrow button have labels ("Unlock with Touch ID",
"Unlock"); tab order is Touch ID, password, arrow, key file, new database.

## 2. Sidebar (`BrowserView.swift`, `EntryIconView.swift`)

Decided with the user: variant B icons (a coloured symbol, no tile behind it) with the neutral
grey selection highlight of variants A and C (the system list highlight, not orange).

**Structure:**

```
All Entries               11
DEMO                          <- section header: the root group's name
  Work                     5
  Personal                 4
    Shopping               2
  Banking                  2
  Recycle Bin
```

- "All Entries" is a fixed first row. It lists every entry outside the recycle bin. It needs a
  sentinel selection id in `VaultSession` (not a group UUID), and `visibleEntries` returns all
  entries for it. A new entry created while it is selected goes into the root group.
- The root group is no longer its own row; its name is the section header and its children are
  the top-level rows. Entries that sit directly in the root group show under "All Entries".
  The root's context menu items (new group, etc.) move to the section header's context menu.
  *(Assistant's call.)*
- Right-aligned count per row, secondary colour, tabular digits. The count includes subgroups'
  entries; the recycle bin row has no count. *(Assistant's call.)*
- The recycle bin keeps its trash symbol, in grey.

**Group icons.** Each group row shows an SF Symbol, 16 pt, tinted, without a background tile.

- If the group's icon is one of KeePass' folder icons (built-in 48 or 49), Oxkey picks the symbol
  from the group's name with a small keyword table, case-insensitive, English and German, e.g.
  work/arbeit/job → `briefcase`, personal/privat → `person`, bank/banking/finance/finanzen →
  `building.columns`, shopping/einkauf → `cart`, email/mail → `envelope`,
  social → `bubble.left.and.bubble.right`, dev/development/code →
  `chevron.left.forwardslash.chevron.right`, server/hosting → `server.rack`,
  games/gaming/spiele → `gamecontroller`, travel/reisen → `airplane`, home/zuhause → `house`,
  wifi/network/netzwerk → `wifi`, import → `square.and.arrow.down`. No match → `folder`. The builder
  may extend the table.
- Any other built-in icon or a custom icon is shown as it is (`EntryIconView`).
- **Colour** comes from the group's name: a stable hash of the name (not `hashValue`, which changes
  per launch) picks one of about 8 muted colours (blue, green, pink, purple, teal, yellow, red,
  orange; mockup values like `#6AA8E0`, `#6CC492`, `#E07BB0`, `#A18CE6`). The same name always gets
  the same colour; renaming may change it. Custom (PNG) icons are not tinted. Each colour comes as a
  light/dark pair so it has enough contrast in both appearances. "All Entries" uses the accent orange.
- **Changing the icon:** the group context menu gets "Change Icon…", which opens the existing
  `IconPickerView` grid of built-in icons ("Choose Image…" and "Download Favicon" are hidden for
  groups). Choosing a folder icon (48/49) brings the name-based symbol back. The choice is stored in
  the database, so KeePassXC shows it too.

**Core change:** `Vault::set_group_icon(group_id, icon: EntryIcon)` in `core/src/vault.rs`, built-in
icons only, marking the database dirty like other edits. A test in `core/tests/edit.rs` covers
setting it, saving, reopening, and rejecting an unknown group id. `GroupNode.icon` already carries
the icon to the UI.

## 3. Website icons for all entries

**Triggers:**

- A menu item "Download Website Icons…" in the File menu next to the import item, and in the entry
  list's context menu. It covers the whole database, not just the visible list.
  *(Assistant's call.)*
- Right after a successful import (`ImportView` → `importCSV`): a prompt "Download website icons for
  the imported entries?" with "Download" and "Not Now". Here it covers only the imported group.
  The user wants this offered after every import.

**Behaviour:**

- Candidates: entries outside the recycle bin with the default icon (`builtin(0)`) and a URL that
  `Favicon.siteURL` accepts. Entries with any other icon are skipped.
- One fetch per host (`Favicon.fetch`); every entry with that host gets the same PNG. The core
  already reuses an identical image instead of storing it twice.
- At most 4 fetches at a time.
- Runs regardless of the "Download website icons automatically" setting, because the user started it.
- Progress appears in the toolbar ("Icons 12/40") with a cancel button. Locking or closing the
  database cancels it (the existing `attempt` token pattern).
- Before applying, each entry is re-checked: still default icon, same URL (as
  `downloadIconIfDefault` does).
- Results are applied in one batch so the tree reloads and auto-save runs once, not once per entry.
  Each changed entry gets a history version, as with any icon change today.
- At the end, a short message: "31 icons downloaded, 9 sites had none." Failures are not listed.

## Constraints

- macOS 14 deployment target, SwiftUI, `VaultSession` stays the single state owner.
- UI text stays English like the rest of the app; the mockups were German only for the discussion.
  *(Assistant's call.)*
- `make test` and `make build` pass; `README.md` (Features) and `docs/ROADMAP.md` are updated per
  the feature workflow in CLAUDE.md.
- App tests in `apps/macos/OxkeyTests/` for the new session logic: "All Entries" selection and
  `visibleEntries`, and the bulk download picking candidates, deduplicating hosts and skipping
  non-default icons, using the injectable `fetchFavicon` of `VaultSession.init`.

## Left to the builder

- Exact spacing, font sizes, animation timing and colour values, within the descriptions above.
- The full keyword table for group symbols and the colour palette.
- Where exactly the bulk-download progress sits in the toolbar.
- How the batch apply works: one `mutate` around several icon calls, or a core method taking
  several entries at once.

Mockups from the discussion are in `.superpowers/brainstorm/*/content/` (`login-v2.html` for
"Horizont", `sidebar.html` variant B). They are gitignored.
