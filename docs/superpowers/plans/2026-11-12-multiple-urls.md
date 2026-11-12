# Several URLs per entry (websites and Android apps in one entry)

## Goal

One vault entry carries several addresses: its website, further websites and Android apps
(`androidapp://<package>`). Autofill on the site, in the browser extension, in Mac AutoFill and in a
native Android app all find the same entry, and the entry's page in the app lists the apps next to the
websites. Today the core compares one URL field only, so a site and its app need two entries (or, since
0.6, the app must have verified App Links for the site).

Non-goals: fetching `assetlinks.json` (no network), editing URLs in bulk, a separate "Apps" tab, iOS.

## Format

Extra addresses live in `KP2A_URL_1`, `KP2A_URL_2`, ... fields, the convention of Keepass2Android and
KeePassXC's "Additional URLs", so files stay readable by them. Order is the number. The main `URL` field stays
the first address. `KP2A_URL` without a number is read too (KeePassXC writes it for the first extra URL in some
versions). Oxkey writes `KP2A_URL_<n>` with consecutive numbers starting at 1 and removes the other `KP2A_URL*`
fields it rewrote. To verify before building: what `keepassxc-cli` and a current KeePassXC write and accept
(`KEEPASSXC_CLI` ignored test).

## Core (`core/`), the only place with logic

1. `entry_urls(e) -> Vec<String>`: `URL` first, then the `KP2A_URL*` fields in number order; trimmed, empty ones dropped.
2. Matching uses all of them:
   - `entries_for_url`: an entry matches when any of its URLs matches; "exact host first" ranks by the best URL.
   - `entries_for_android_app`: any URL equal to `androidapp://<package>`.
   - `credential_identities`, `check_login`, and the "URL must fit the page" test in `save_login` (`vault.rs`, near the
     `android_package(&entry_url)` check) take the same list.
   - `save_only` still returns nothing everywhere; the recycle bin is still skipped.
3. Model: `EntryDetail.extra_urls: Vec<String>` (left out of `custom_fields`, like `passkey`).
   `EntryDraft.extra_urls: Option<Vec<String>>` with `#[uniffi(default = None)]`: `Some` replaces the whole list
   (de-duplicated, trimmed, empty dropped), `None` keeps it, like `tags`. Existing positional call sites keep compiling.
   `set_fields` keeps `KP2A_URL*` fields through a custom-field replace (as it does for `KPEX_PASSKEY_*`), and
   `check_custom_fields` rejects a custom field with such a name.
4. `Vault::add_url(entry_id, url)`: adds an address (`androidapp://pkg` exactly, or a web address through `new_entry_url`)
   unless an existing URL already covers it; old version goes to history; `NotFound` for a missing or recycled
   entry, `InvalidOperation` for anything else. This is what "link this app" calls, so Kotlin holds no edit logic.
5. `merge.rs`: confirm that two edits to different `KP2A_URL_n` fields merge like any field and that a renumbering
   on one side cannot lose an address (test it; fall back to refusing the merge if it can).

## Android (`apps/android`)

6. Entry page (`EntryDetailScreen.kt`): one "Websites and apps" block. Websites as today (the URL row), apps as the
   installed app's label with the package below it, or the package alone when the app is not installed.
   Visible apps only need the label; no new permission.
7. Editor (`EntryEditorScreen.kt`): "More websites and apps" rows, add and remove, sent as `extraUrls`.
8. Link on pick: when the user fills a native app from "Other logins" (`AutofillAuthActivity.pickOther`), a
   checkbox "Remember this app for this entry" (decision: on by default) calls `add_url` and saves through the path
   `AutofillSaveActivity` already uses (hash check, backup, merge). Off or a failed save never blocks the fill.
9. `verifiedHosts` (0.6) stays: apps without a linked entry still find entries of their verified sites.

## Mac and desktop

The core change gives AutoFill, the browser extension and the desktop matching for free. Until their editors show
`extra_urls`, those addresses are kept but not visible or editable there, where today they appear as custom fields
named `KP2A_URL_n`. Follow-up items: Mac editor and Tauri editor rows, one each (not part of this branch).

## Tests

- Core (`core/tests/autofill.rs`, `edit.rs`): extras match by site and by app; exact-host ordering across URLs;
  `save_only` and recycle bin still excluded; `save_login`/`check_login` fit through an extra URL; draft `None` keeps,
  `Some` replaces, order and de-duplication; save, reopen, round trip; `add_url` cases (new app, already covered,
  missing entry); merge of two edits (`merge.rs` / `save.rs`); ignored KeePassXC compatibility test.
- Android (`androidTest`): detail shows the app label and the package fallback; editor adds and removes rows; picking an
  entry from "Other logins" with the checkbox on links the app, off does not.
- Run `make test`; run the Android tests with `adb shell am instrument` (never `connectedAndroidTest`, which
  uninstalls the app and its data) and restore the app's prefs afterwards.

## Open decisions

- Mac/desktop interim visibility (above): accept, or ship the editor rows in the same release.
- Checkbox default for "Remember this app".
- Whether `KP2A_URL` without a number should be rewritten to `KP2A_URL_1` on save or left alone.
