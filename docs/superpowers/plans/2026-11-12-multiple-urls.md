# Several URLs per entry (websites and Android apps in one entry)

## Goal

One vault entry carries several addresses: its website, further websites and Android apps
(`androidapp://<package>`). Autofill on the site, in the browser extension, in Mac AutoFill and in a
native Android app all find the same entry, and (step 2) the entry's page lists the apps next to the websites.
Today the core compares one URL field only, so a site and its app need two entries (or, since 0.6, the app
must have verified App Links for the site).

Two steps, two branches. Step 1 changes matching only and no record, so nothing hides or rewrites a field.
Step 2 adds the model, the editors and the Android display. The egm review of the first draft found the
merge rule, the parsing rules and the Mac/desktop regression missing; they are settled below.

Non-goals: fetching `assetlinks.json` (no network), bulk editing, a separate "Apps" tab, iOS, importers
(`bitwarden.rs`, `psono.rs` keep taking the first URL).

## Format (both steps)

Extra addresses are the fields `KP2A_URL`, `KP2A_URL_1`, `KP2A_URL_2`, ... (Keepass2Android and KeePassXC's
"Additional URLs"; the KeePassXC 2.8.0 binary carries the constant `KP2A_URL` and the label, and scans the
fields by prefix). Rules, one helper `entry_urls(e) -> Vec<String>` in `core/src/vault.rs`:

- Order: `URL`, then bare `KP2A_URL`, then `KP2A_URL_<n>` by number ascending (`_10` after `_2`).
- Key match is case-sensitive; `<n>` must be digits only; any other `KP2A_URL*` key is ignored.
- Values are trimmed; empty ones dropped; exact duplicates dropped, first kept.
- Foreign key names, numbers and order are never rewritten by step 1. Step 2 rewrites the fields only when the
  user's list differs from the current one, and keeps the existing key of an address that stays.

Merge: the core merges per entry (`core/src/merge.rs`, keepass `Database::merge`): the newer version of an entry
wins whole and the other goes to history. Two devices that edit the same entry's addresses at once therefore
keep one side; the other is recoverable from history. Accepted; no union in `merge.rs`.

## Step 1: the core matches every URL (branch `feat/multiple-urls-core`)

No record changes: `EntryDetail`, `EntryDraft`, `set_fields`, `custom_fields` and `check_custom_fields` stay as
they are. The fields remain visible and editable as custom fields on Mac, desktop and Android, and the files
round-trip untouched. A user links an app today by adding the custom field `KP2A_URL_1` = `androidapp://<package>`
(README says so).

1. `entry_urls` as above.
2. Use it in:
   - `entries_for_url` (`vault.rs:443`): an entry appears once, ranked by its best URL (exact host first, then
     parent domains); tree order inside each group.
   - `entries_for_android_app` (`vault.rs:464`): any URL equal to `androidapp://<package>`.
   - `credential_identities` (`vault.rs:854`): one identity per distinct site of an entry, none for an app-only
     entry; `entry_id` may repeat, so check that `AutoFillShare` copes.
   - the fit test in `save_login` (`vault.rs:812`): any URL fits. `check_login` follows through the two lookups;
     update its doc comment.
   - `search` (`vault.rs:425`): the haystack includes the extra URLs.
3. `save_only` still returns nothing everywhere and the recycle bin is still skipped.

Known limit until step 2: the Android "Other logins" search (`filterEntries`, `AutofillSheet.kt`) matches
`EntrySummary.url` only, so it does not find an entry by an extra URL. Matching and filling are not affected.

Tests (`core/tests/autofill.rs` for lookups, a unit test in `vault.rs` for the parser):
- Table for `entry_urls`: bare, `_1`, `_2`, `_10`, gap (`_1`,`_3`), `_0`, `_01`, wrong case, `KP2A_URLX`, empty and
  duplicate values, bare plus `_1`.
- An extra URL matches a site and an app; exact-host ranking across several URLs; an entry once; `save_only` and
  the recycle bin excluded; `save_login` with an entry whose extra URL fits; search finds an extra URL;
  `credential_identities` with two URLs on one domain gives one identity.
- Round trip: a file with bare plus `_1` fields is saved by Oxkey and the fields come back byte for byte equal.
- Fixtures: build the cases through `set_fields` custom fields (the public API can write any key today), no new fixture.
- Android `AutofillVaultTest`: one case that an app finds an entry through an extra URL.
Docs: README Features, tick the roadmap item and add the step 2 item, `core/src/vault.rs` doc comments.
Proof: `cargo test -p oxkey-core`, `make test`, the Android test via `adb shell am instrument` (never
`connectedAndroidTest`; restore the app's prefs after).

## Step 2: model, editors, Android display (branch `feat/multiple-urls-ui`, after step 1)

Only with real use of step 1 behind it. It must not hide the fields before every editor can edit them.

Core
- `EntryDetail.extra_urls: Vec<String>` (`#[serde(default)]`), also in `HistoryVersion.entry`; `restore_version`
  restores them. `EntryDraft.extra_urls: Option<Vec<String>>`, `#[uniffi(default = None)]`: `Some` replaces the list
  (trimmed, de-duplicated by exact string, empty dropped), `None` keeps it; `Some(vec![])` removes all parseable
  address fields. Compile fallout: every `EntryDraft`/`EntryDetail` literal in `vault.rs` (4 places), `import.rs`,
  `apps/desktop/src-tauri/src/lib.rs`, about 20 in `core/tests/`; desktop `api.ts` types and `dev-mock.ts`.
- One shared predicate (like `is_passkey_field`) leaves the address fields out of `custom_fields()`, `unchanged()`
  (which also compares `extra_urls`), the `retain` in `set_fields` and `check_custom_fields` (which must not
  reject existing data).
- `Vault::add_url(entry_id, url) -> Result<bool, VaultError>` (true = added, false = already there): an app URL
  must pass `android_package`, a web address `new_entry_url`; "already there" means equal to one of `entry_urls`
  (not `site_matches`, so a subdomain is a new address); stored under the next free `KP2A_URL_<max+1>` (bare counts
  as 0), no renumbering; empty main `URL` is not special; `NotFound` for a missing or recycled entry; lock held
  from lookup to write and history kept, as in `save_login`.
- Rebuild the bindings (`scripts/build-android-core.sh`, `scripts/build-xcframework.sh`); a stale `.so` fails at load.

Android
- `EntryDetailScreen.kt`: block "Websites and apps": websites as links, apps as the installed label (existing
  `appLabel`) with the package below, the package alone when the label is unavailable (package visibility: the
  manifest `<queries>` cover https handlers only). History lists them too.
- `EntryEditorScreen.kt`: rows to add and remove, sent as `extraUrls` only when changed.
- `filterEntries` and `AutofillSheet` search include extra URLs (via `EntrySummary` or core `search`).
- "Remember this app for this entry" in `AutofillAuthActivity.pickOther`: apps only (never for a web domain),
  default off, text names the app label and package. `AutofillAuthActivity` has no save path today, so
  `AutofillVault` gets one: open, `add_url`, save (core's hash check and merge apply; Kotlin backup as in
  `saveNow`), refused for a read-only database, run under `NonCancellable` because `finishWith` ends the
  activity, result shown as "Linked" or "Could not save". A failed save never blocks the fill.

Mac and desktop
- Editor rows for the addresses (SwiftUI and Tauri), shipped with or before the core change that hides the
  fields. Favicon and URL row use the first web address, not an `androidapp://` one.

Tests: named per file: `EntryDetailTest`, `EditorTest`, `AutofillVaultTest`; core `edit.rs` (draft `None` keeps,
`Some` replaces, `unchanged` writes no history, history and restore keep addresses), `add_url` cases, a merge test
with two edits to one entry's addresses (newer wins, other in history); a failed link save leaves no half link.

## Open decisions (step 2)

- Hide the fields in the editors only together with the Mac and desktop rows, or keep them visible as read-only.
- Rewrite a bare `KP2A_URL` to `_1` on save: no (kept as is).
