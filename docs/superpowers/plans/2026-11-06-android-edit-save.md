# Android: edit entries and save safely

> Executed inline (superpowers:executing-plans). Spec for the app: `docs/superpowers/specs/2026-11-06-android-app-design.md`; this plan lifts its "no editing, no saving" non-goal for entries.

**Goal:** Edit, create and delete entries on Android and save them back into the chosen file without risking the database.

**Architecture:** The core owns all edit logic (`save_entry`, `delete_entry`); `export_bytes()` gives the bytes plus the edit generation, `mark_saved(generation)` clears dirty. Kotlin adds only the file writing (`FileSaver`) and autosave in `VaultSession` (like the Mac app: every edit saves).

## Decisions (assistant's calls, user chose "go" after the backup proposal)

- Android cannot write atomically into a picked document. Before every overwrite `FileSaver` (1) reads the file's current bytes and refuses if their SHA-256 differs from what Oxkey last read or wrote ("The file changed outside Oxkey. Reopen it."; no merge on Android yet), (2) copies those bytes to a private backup (`filesDir/backups/`), (3) writes with mode `wt`, (4) reads the file back and compares the hash; on mismatch it writes the backup back and reports the error.
- Autosave after each edit, off the main thread, one at a time; edits made during a save are saved by a following one (`mark_saved(generation)` handles it).
- Locking flushes one pending save first; if that fails the changes are lost and the unlock screen says so.
- Write access: the picker grant is kept with read and write. A database picked earlier with read access only is read-only: editing is hidden and a banner offers "Choose the file again".
- Scope: edit title, username, password, URL, notes of an entry (custom fields untouched), new entry in the open group (root from All Entries), delete (recycle bin; permanent inside it, with confirmation). Not now: groups, custom fields, password generator, attachments, history, key-file changes, merge.

## Tasks

1. **FileSaver + save pipeline** (`session/FileSaver.kt`, `VaultSession.save`): tests with file URIs: saves and backs up; refuses when the file changed; read-only detection.
2. **Edit operations in `VaultSession`** (`saveEntry`, `deleteEntry`, tree refresh, autosave, `saveError`): tests reopen the written file and see the change; delete goes to the recycle bin; lock flushes.
3. **Editor UI** (`ui/EntryEditorScreen.kt`, buttons in detail/browse, read-only banner): UI tests for editing, creating, deleting, banner.
4. **Docs and merge:** README, ROADMAP, BUILDING; ff-only merge into `main`.
