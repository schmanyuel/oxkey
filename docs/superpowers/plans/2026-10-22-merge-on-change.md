# Merge on External Change — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When the database file was changed by another app (sync client, KeePassXC, another device) since Oxkey opened or last saved it, saving merges the file's changes into the open database instead of refusing, whenever that is safe.

**Architecture:** `Vault::save` today refuses with `ChangedOnDisk` when the file's SHA-256 differs from the one recorded at open/last save. Instead it now reads the file, opens it with the vault's key and merges it into a snapshot of the open database with the `keepass` crate's `Database::merge` (feature `_merge`, MIT, already in the crate we use). That merge does not handle attachments: it copies entries and history versions from the other database together with their `AttachmentId`s, which index a per-database pool (`keepass-0.17.0/src/db/merge.rs:581` "TODO: attachments"). Oxkey cannot rewrite those IDs through the crate's public API. So the merge only runs when it is provably safe: every attachment ID in the file's pool exists in ours with identical data; afterwards every merged entry version's attachments are checked against the version it came from. If either check fails, nothing is merged and the existing `ChangedOnDisk` prompt appears (Reopen / Keep Editing). The merge logic lives in a new `core/src/merge.rs`; Swift only reloads its tree after a save that merged.

**Tech Stack:** Rust (`keepass 0.17` with `_merge`), UniFFI, SwiftUI.

**Spec:** `docs/ROADMAP.md` item "Merge on external change (instead of refusing save)". User decision (2026-10-22): "Safe merge" — merge only when both files' attachments line up, verify attachments of every merged entry, otherwise fall back to today's prompt; no vendoring or patching of the `keepass` crate.

## Global Constraints

- Read `CLAUDE.md` first. Clean-room: never open Strongbox, MacPass, KeePassium or KeePassXC source code. The `keepass` crate source (`~/.cargo/registry/src/*/keepass-0.17.0`, MIT) may be read.
- No new crates and no vendoring/patching of `keepass`. Only the crate feature `_merge` is added (`keepass = { version = "0.17", features = ["save_kdbx4", "_merge"] }`).
- Data safety first: when anything about the merge is uncertain, return `ChangedOnDisk` and write nothing. Never write a merged result that failed a check.
- Format, crypto and edit logic only in `core/`; the core stays platform-neutral (CI runs `cargo test` on Linux).
- Attachments: follow the rules in `CLAUDE.md` (never `remove_attachment_by_name`/`add_attachment` over an existing name directly; call `remove_unused_attachments()` after history changes). The merge leaves attachment back-references stale, so `remove_unused_attachments()` must run on the merged database before it is checked, serialized or kept.
- Match surrounding style: short doc comments that say why, `ponytail:` comments for deliberate ceilings, no comment noise. English UI strings, US spelling.
- Tests: `cargo test -p oxkey-core`, `cargo clippy -p oxkey-core --all-targets` (no warnings), `make test`, `make build`. `make test`'s two Touch ID keychain tests (`testTouchIDStoreAddsAndRemovesWithoutPrompt`, `testUnlockRemembersAndForgetsTouchID`) fail with `-25308` in non-interactive agent sessions; that is known and environmental. KeePassXC tests are `#[ignore]` and run with `KEEPASSXC_CLI=/Applications/KeePassXC.app/Contents/MacOS/keepassxc-cli cargo test -p oxkey-core -- --include-ignored`.
- Commit on branch `feat/merge-on-change`, Conventional Commits, body explains user-visible behavior, last line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never push, never merge.
- Hooks: a "Fact-Forcing Gate" hook may block the first Bash/Edit/Write and ask for facts; answer briefly and retry the same call. The user's instruction: "Continue with the plan now" (next roadmap item, merge on external change; attachment handling: "Safe merge"). A caveman hook may elide function bodies in tool output with a `<<ccr:…>>` handle; recover with `mcp__caveman__caveman_retrieve` (load via ToolSearch `select:mcp__caveman__caveman_retrieve`).

## Review Focus

1. An edit made in Oxkey while the merging save runs (the KDF takes seconds): it must not be lost, and the file's changes must not be lost on the next save either.
2. The file was replaced by an unrelated database that happens to use the same password (different root group UUID): must not be merged.
3. The file was changed again while Oxkey was merging (sync client writes twice): nothing is written, `ChangedOnDisk`.
4. Attachments present in both files and unchanged, with edits elsewhere: after the merge and a reopen, every entry's and every history version's attachments have the same bytes as before.
5. The master key was changed on the other device, or the file is now corrupt or truncated: `ChangedOnDisk`, file untouched, vault still dirty.

---

### Task 1: Core — safe merge function

**Files:**
- Create: `core/src/merge.rs`
- Modify: `core/Cargo.toml` (`_merge` feature), `core/src/lib.rs` (`mod merge;`)
- Test: unit tests in `core/src/merge.rs`

**Interfaces:**
- Produces: `pub(crate) fn merge(ours: &Database, theirs: &Database) -> Option<Database>` — the merged database (a modified clone of `ours`, attachment back-references rebuilt), or `None` when merging is not safe. `ours` is the open database's snapshot, `theirs` the file's current content.

- [ ] **Step 1: Failing unit tests** in `merge.rs` (build databases in code with `Database::new()`/`with_config`, `root_mut().add_entry()`, `add_attachment`; clone one database to get "the same file", then edit both sides, setting `times.last_modification` explicitly so ordering is deterministic):
  - `merges_independent_edits`: ours edits entry A's password, theirs edits entry B's title and adds entry C → result has ours' A, theirs' B, and C.
  - `newer_edit_wins_and_older_goes_to_history`: both edit entry A, theirs later → A has theirs' password, and ours' version is in A's history.
  - `deletion_in_theirs_is_applied`: theirs deletes entry B (`remove()`, so `deleted_objects` records it), ours untouched → B gone.
  - `refuses_unrelated_database`: different root group UUIDs (`Database::new()` twice) → `None`.
  - `refuses_when_attachment_ids_disagree`: both start with entries A and B without attachments; ours adds attachment `"a.txt"` = `b"ours"` to A, theirs adds `"b.txt"` = `b"theirs"` to B (both get `AttachmentId` 0 with different data) → `None`.
  - `keeps_shared_attachments_intact`: base has entry A with attachment `"doc.pdf"` = `b"pdf"` and one history version that also has it; ours edits A's notes, theirs edits entry B → `Some`, and in the result A's current version and history version both resolve `"doc.pdf"` to `b"pdf"`, and the pool holds exactly one attachment.
  - `attachments_from_theirs_survive_when_ids_line_up`: base without attachments; theirs adds `"t.txt"` = `b"t"` to B (ID 0), ours adds none → `Some`, B resolves `"t.txt"` to `b"t"`.

- [ ] **Step 2: Run** `cargo test -p oxkey-core merge` — FAIL (no `merge`).

- [ ] **Step 3: Implement `merge`** in this order, returning `None` at the first failed check:
  1. `ours.root().id() != theirs.root().id()` → `None` (not the same database).
  2. Compatibility: `let mut merged = ours.clone()`. For every attachment in `theirs.iter_all_attachments()`: if `merged.attachment(id)` exists, its data must be equal (`Value<Vec<u8>>` equality, which includes the protected flag), else `None`. IDs that `merged` lacks (the other app added an attachment, the most common case) are added to `merged` at that same ID, in ascending ID order, by `add_attachment` on a temporary holder entry in `merged`'s root (unique names such as the ID as text); `add_attachment` takes the lowest free ID, so if the returned ID differs from the wanted one → `None`. This makes every ID the crate copies over from `theirs` point at the same bytes.
  3. `merged.merge(theirs)` — `Err` → `None`. Then `merged.remove_unused_attachments()` (the crate does not maintain back-references for copied entries, and deletions leave orphans). Then remove the holder entry without deleting binaries other entries now use, following `detach_attachment` in `vault.rs`: back-references are already rebuilt, so dropping the holder's references keeps every binary another version uses; the holder must not end up in `deleted_objects` (check what `EntryMut::remove` records and avoid or undo it), then `remove_unused_attachments()` again. Add a unit test `holder_entry_leaves_no_trace`: after a merge that needed the holder, no entry has the holder's UUID and `deleted_objects` does not contain it.
  4. Verification: collect every version (current and each history version) of every entry in `ours` and in `theirs` as `(entry UUID, last_modification, fields) → attachments by name (name → data)`. Every version in `merged` must match a collected key, and its attachments by name must be equal to the collected ones; otherwise `None`. Read attachments through the public API; for history versions (`Entry` values from `history.get_entries()`), check in the crate source which accessor resolves an attachment name to its ID/data for a detached `Entry`, and resolve IDs through the owning database (`merged.attachment(id)`, `ours.attachment(id)`, `theirs.attachment(id)`).
  Module doc: what the crate merge does (UUIDs, newer modification wins, the other version goes to history, `deleted_objects`) and why the two checks exist (point to the crate TODO). `ponytail:` comment on the refusal: a crate-side attachment remap would let every merge succeed; upgrade when `keepass` fixes its TODO.

- [ ] **Step 4: Run** `cargo test -p oxkey-core merge` — PASS; `cargo clippy -p oxkey-core --all-targets` clean.

- [ ] **Step 5: Commit** `feat(core): merge another version of the database when attachments line up`.

### Task 2: Core — save merges instead of refusing

**Files:**
- Modify: `core/src/vault.rs` (`Vault::save`, helpers near `serialize`/`file_sha256`), `core/tests/save.rs`
- Possibly modify: Rust call sites of `save()` in `core/tests/*.rs` and `core/src/vault.rs` tests (return type changes)

**Interfaces:**
- Consumes: `merge::merge(ours: &Database, theirs: &Database) -> Option<Database>`.
- Produces: `pub fn save(&self) -> Result<bool, VaultError>` (exported via UniFFI as `save() throws -> Bool` in Swift): `Ok(true)` = the file had changed and its changes were merged into the open database (the UI must reload its tree); `Ok(false)` = plain save.

- [ ] **Step 1: Failing integration tests** in `core/tests/save.rs` (two `Vault`s opened on the same temp copy simulate two apps):
  - `save_merges_changes_made_by_another_app`: `a` and `b` open the same file; `a` changes "Bank Login"'s password and saves (`Ok(false)`); `b` adds an entry "New" and saves → `Ok(true)`; `b.is_dirty()` is false; `b`'s tree contains both "New" and the changed Bank Login password; reopening the file shows both.
  - `merge_keeps_both_versions_of_an_entry_edited_twice`: `a` and `b` both edit "Bank Login" (different passwords; make sure `b`'s edit has the later modification time, e.g. sleep 1.1 s between edits since KDBX times have second resolution); `a` saves first, `b` saves → `b`'s password wins, `a`'s password is in the entry's history after reopen.
  - `merge_applies_a_deletion_from_the_other_app`: `a` deletes an entry for good (whatever the `Vault` API offers: delete inside the recycle bin or empty it) and saves; `b` edits another entry and saves → the deleted entry is gone in the file.
  - `merge_keeps_attachments`: give an entry an attachment and a history version through the `Vault` API and save; then open `a` and `b`; `a` edits another entry's password and saves; `b` edits the attachment entry's notes and saves → `Ok(true)`, and after reopen the attachment bytes are unchanged in the entry and its history versions.
  - `save_refuses_when_attachments_do_not_line_up`: `a` and `b` open; `a` adds attachment `x.txt` (`b"a"`) to one entry and saves; `b` adds `y.txt` (`b"b"`) to another entry and saves → `Err(ChangedOnDisk)`, file bytes equal to what `a` wrote, `b.is_dirty()`.
  - `save_refuses_when_file_cannot_be_opened`: replaces the existing `save_refuses_when_file_changed`: truncate the file to half → `Err(ChangedOnDisk)`, file untouched, still dirty. Plus a file saved with another password: build it with the `keepass` crate in the test (open the fixture bytes, `Database::save` with `DatabaseKey::new().with_password("other")`, write over the temp copy) → `Err(ChangedOnDisk)`.
  - `save_refuses_unrelated_database`: overwrite the file with a freshly created database (`Vault::create` on another temp path with the same password, copy its bytes over) → `Err(ChangedOnDisk)`.
  - Keep `failed_save_leaves_original_intact` and all other existing tests passing (adjust for the `bool` return).
  - `#[ignore = "needs KEEPASSXC_CLI"]` test `merges_an_entry_added_by_keepassxc`: open `v`, then `keepassxc-cli add` an entry to the file (password via stdin, like `keepassxc_export`), edit something in `v`, save → `Ok(true)` and both changes in the file (check with `keepassxc_export`).

- [ ] **Step 2: Run** `cargo test -p oxkey-core --test save` — new tests FAIL.

- [ ] **Step 3: Implement** in `Vault::save`, keeping the existing snapshot/KDF/lock structure:
  1. After serializing the snapshot, read the file bytes once and hash them. Same hash as `file_hash` → write as today, `Ok(false)`.
  2. Different: open those bytes with the snapshot's key (`Database::open` on a `Cursor`, as `from_bytes` does; any error → `ChangedOnDisk`). `merge::merge(&snapshot_db, &theirs)`: `None` → `ChangedOnDisk`. Serialize the merged database (second KDF run, outside the state lock).
  3. Right before writing, hash the file again: it must still equal the hash of the bytes that were merged; otherwise `ChangedOnDisk` (ponytail: no retry loop; the next save tries again). Write atomically.
  4. Under the state lock: if no edit happened during the save (`st.generation == generation`): `st.db = merged`, `file_hash` = hash of the written bytes, `dirty = false`. If an edit happened meanwhile, leave `st.db`, `file_hash` and `dirty` unchanged: the live database lacks the file's changes, so the next save must see the file as changed and merge again (Review Focus 1). Return `Ok(true)`.
  Update the doc comment of `save` (merge behavior, return value, `ChangedOnDisk` only when merging is not possible). Plain saves keep their exact current behavior. Add a unit test in `vault.rs`'s test module for step 4's edit-during-save branch if it can be reached deterministically (e.g. by factoring the "finish" step into a small function taking the snapshot generation); otherwise state in the report why not.

- [ ] **Step 4: Run** `cargo test -p oxkey-core` — all PASS; clippy clean.

- [ ] **Step 5: Commit** `feat(core): merge external changes on save`.

### Task 3: Mac app and docs

**Files:**
- Modify: `apps/macos/Oxkey/VaultSession.swift` (`save()`, `changedOnDiskMessage`), `apps/macos/OxkeyTests/VaultSessionTests.swift`, `README.md`, `docs/ROADMAP.md`, `CLAUDE.md` (Concurrency bullet of the Core section)

**Interfaces:**
- Consumes: `Vault.save() throws -> Bool` (true = merged).

- [ ] **Step 1: Failing app test** `testSaveMergesChangesFromAnotherApp` in `VaultSessionTests`: unlock a session on a temp copy; open a second `Vault` on the same file (OxkeyKit directly), add an entry "From elsewhere" there and save it; in the session, make an edit and `await session.save()` → no error, `session.isDirty == false`, and the session's tree contains "From elsewhere".

- [ ] **Step 2: Implement** in `VaultSession.save()`: keep the `Bool` result of `vault.save()`; if it is true and the attempt token still matches, reload the tree the same way `mutate` does after an edit (read `mutate` and `reloadTree()` first; keep selection and search consistent) without marking the session dirty. `changedOnDiskMessage` becomes: "The database was changed by another app, and the changes could not be merged automatically. Your changes were not saved."

- [ ] **Step 3:** `make test` (all pass except the two known Touch ID keychain tests) and `make build`.

- [ ] **Step 4: Docs.** README Features: add "Merges changes that another app or device made to the file (sync, KeePassXC) when saving; if both sides changed attachments in a way that cannot be reconciled, it asks to reopen instead." ROADMAP: tick "Merge on external change (instead of refusing save)" and append "; refuses when attachments do not line up (keepass crate limitation)". CLAUDE.md Core → Concurrency bullet: replace "(`ChangedOnDisk` if different)" with: if different, the file is opened and merged (`merge.rs`, only when attachment IDs line up), else `ChangedOnDisk`.

- [ ] **Step 5: Commit** `feat(macos): reload after a save merged external changes`.
