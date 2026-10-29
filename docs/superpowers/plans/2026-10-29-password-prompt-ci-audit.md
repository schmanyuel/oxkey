# Password re-prompt, CI and database audit Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship the next three free-team items of `docs/ROADMAP.md` (Mac app): (1) ask for the master password again every N days even with Touch ID, (2) CI for core, Swift package, app and extension, (3) a database audit (weak, reused, breached passwords).

**Architecture:** (1) is Swift only: `VaultSession` stamps the last password unlock per database in `UserDefaults` and hides the Touch ID path while the stamp is older than the setting; stored Touch ID credentials are kept. (2) is one workflow file. (3) puts analysis in `core/src/audit.rs` (exported through `Vault`), the HIBP range request in Swift (`Favicon.swift` is the only network access today, so the check is a button the user presses), and a sheet in the Mac app.

**Tech Stack:** Rust (`oxkey-core`, UniFFI, new dependency `zxcvbn` 3, MIT), SwiftUI, XCTest, GitHub Actions.

**Spec:** `docs/ROADMAP.md` lines 45-52 (no separate spec; decisions are in this plan).

## Global Constraints

- Clean-room, MIT; new dependencies must be MIT/Apache-2.0/BSD (`zxcvbn` is MIT).
- Format, crypto and analysis live in `core/`; Swift has no audit logic besides the HTTP call.
- Feature workflow: one branch `feat/<name>` per task, `make test` and `make build` green, README Features and ROADMAP tick updated, Conventional Commits, `git merge --ff-only` into `main`. Do not push without asking.
- Touch ID credentials are never deleted by the re-prompt.

## Review Focus

- Database opened for the first time with the new setting (no stamp yet): must not demand the password at once; stamp it now.
- Setting changed to "Never" (0 days): Touch ID always allowed.
- Entries in the Recycle Bin: not counted as weak or reused.
- Empty passwords: neither weak nor reused (an empty field is not a shared password).
- HIBP request must not send the password or the full hash: only the first 5 hex characters.

---

### Task 1: Master password re-prompt (`feat/password-prompt`)

**Files:**
- Modify: `apps/macos/Oxkey/SettingsView.swift` (new `Preferences.passwordPromptDays`, default 7, picker Never/7/14/30)
- Modify: `apps/macos/Oxkey/VaultSession.swift`
- Modify: `apps/macos/Oxkey/UnlockView.swift`
- Test: `apps/macos/OxkeyTests/VaultSessionTests.swift`

**Interfaces:**
- Produces: `VaultSession.passwordPromptDue(for fileURL: URL, now: Date = .now) -> Bool`

- [ ] **Step 1: Failing tests** in `VaultSessionTests`: `testPasswordPromptNotDueWithoutStamp` (fresh defaults: false, and afterwards a stamp exists), `testPasswordPromptDueAfterInterval` (stamp 8 days ago, setting 7: true), `testPasswordPromptNotDueWhenNever` (setting 0, stamp 400 days ago: false), `testPasswordUnlockRestampsPrompt` (unlock with password: due is false with `now` = stamp + 1 s).
- [ ] **Step 2: Run** `xcodebuild ... test -only-testing:OxkeyTests/VaultSessionTests`; expect compile failure.
- [ ] **Step 3: Implement** `passwordPromptDue` (stamp dictionary `[path: Date]` under key `passwordUnlocks`; missing stamp means stamp now and return false). Stamp in the public `unlock(fileURL:password:keyfileURL:rememberTouchID:)` and `create(...)` after `state == .unlocked`, not in the Touch ID path. `Preferences.register` default `passwordPromptDays: 7`.
- [ ] **Step 4:** `offerTouchIDAtLaunch` and `unlockInteractively` skip Touch ID when due. `UnlockView`: `showsTouchIDButton` also requires `!session.passwordPromptDue(for:)`; when due show a caption under the field: "For safety, enter your master password every N days. Touch ID works again afterwards." The "next time" checkbox logic is unchanged (`rememberTouchID` starts true so credentials are kept).
- [ ] **Step 5: Run** the tests, expect PASS; `make build`.
- [ ] **Step 6:** README Features line + ROADMAP tick, commit `feat(macos): ask for the master password again every few days`, merge.

### Task 2: CI (`feat/ci`)

**Files:**
- Modify: `.github/workflows/rust.yml` (rename to `ci.yml`), `Makefile`

- [ ] **Step 1:** Jobs: `core` (ubuntu: `cargo build`, `cargo test`), `extension` (ubuntu: Node 22, `cd extension && npm test`), `macos` (macos-15: add rust targets `aarch64-apple-darwin x86_64-apple-darwin`, `brew install xcodegen`, `make test` with signing off via `XCODEBUILD_FLAGS="CODE_SIGNING_ALLOWED=NO DEVELOPMENT_TEAM="`).
- [ ] **Step 2:** `Makefile`: `XCODEBUILD` takes extra flags from `XCODEBUILD_FLAGS` so CI can pass the signing overrides without changing local builds (and `-allowProvisioningUpdates` stays for local).
- [ ] **Step 3: Verify locally:** `make test` unchanged and green; the workflow parses as YAML. The macOS job can only be proven by a run on GitHub; say so.
- [ ] **Step 4:** README/ROADMAP tick (CI), commit `chore: CI for core, extension and the Mac app`, merge.

### Task 3: Database audit (`feat/audit`)

**Files:**
- Create: `core/src/audit.rs`, `core/tests/audit.rs`
- Modify: `core/Cargo.toml` (`zxcvbn = "3"`), `core/src/lib.rs`, `core/src/vault.rs` (`audit`, `breach_probes`), `core/src/model.rs` (records)
- Create: `apps/macos/Oxkey/AuditView.swift`, `apps/macos/Oxkey/Breach.swift`
- Modify: `apps/macos/Oxkey/VaultSession.swift`, `apps/macos/Oxkey/OxkeyApp.swift` (menu "Audit Passwords…")

**Interfaces:**
- Produces (core, `uniffi::Record`): `AuditReport { weak: Vec<AuditEntry>, reused: Vec<ReusedGroup> }`, `AuditEntry { id, title, username, group_name }`, `ReusedGroup { entries: Vec<AuditEntry> }`, `BreachProbe { entry_id: String, prefix: String, suffix: String }`
- Produces: `Vault::audit(&self) -> AuditReport`, `Vault::breach_probes(&self) -> Vec<BreachProbe>` (uppercase SHA-1 hex, prefix = first 5 chars), free function `breach_count(range_response: String, suffix: String) -> u64`
- Swift: `Breach.fetchRange(prefix:) async throws -> String` (GET `https://api.pwnedpasswords.com/range/<prefix>`, header `Add-Padding: true`)

- [ ] **Step 1: Failing core tests** in `core/tests/audit.rs`: `weak_lists_password123_not_a_long_random_one`, `reused_groups_identical_passwords_only`, `recycle_bin_and_empty_passwords_are_skipped`, `breach_probe_hashes_known_password` ("password" gives prefix `5BAA6`, suffix `1E4C9B93F3F0682250B6CF8331B7EE68FD8`), `breach_count_matches_suffix_and_ignores_padding` (a `…:0` padding line counts as 0).
- [ ] **Step 2: Run** `cargo test -p oxkey-core --test audit`, expect compile failure.
- [ ] **Step 3: Implement** weak = `zxcvbn` score < 3 on the password with title/username as user inputs; reused = non-empty passwords shared by 2+ non-recycled entries, grouped by exact password.
- [ ] **Step 4: Run** the tests, expect PASS; `cargo test -p oxkey-core`.
- [ ] **Step 5: Swift:** `VaultSession.auditReport`, `runBreachCheck()` (groups probes by prefix, one request per prefix, stores `[entryId: Int]`), `AuditView` sheet with sections Weak / Reused / Breached, row click selects the entry and closes the sheet, a "Check for breached passwords" button with a one-line privacy note (only the first 5 characters of each SHA-1 hash are sent). Menu item "Audit Passwords…" disabled unless unlocked.
- [ ] **Step 6:** `make test`, `make build`, README + ROADMAP tick, commit `feat: database audit for weak, reused and breached passwords`, merge.
