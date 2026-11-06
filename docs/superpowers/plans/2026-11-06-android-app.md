# Android App (view-only first version) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A native Android app that looks like the Mac app, opens a `.kdbx` via the system picker, unlocks with password or biometrics, and shows groups, search, entries, TOTP and copy actions.

**Architecture:** The existing Rust core is built with `cargo-ndk` and called through UniFFI Kotlin bindings; no format, crypto or edit logic lives in Kotlin. One `VaultSession` ViewModel owns state (locked/unlocking/unlocked). Compose UI with an own Oxkey theme. Pure UI logic (group symbol, group colour) is plain Kotlin with JVM unit tests; everything touching the core runs as instrumented tests against `core/tests/fixtures/`.

**Tech Stack:** Kotlin, Jetpack Compose (Material 3 components, own theme), AndroidX Biometric, Android Keystore, `cargo-ndk`, UniFFI 0.32 (existing `uniffi-bindgen` crate).

**Spec:** `docs/superpowers/specs/2026-11-06-android-app-design.md` (Mac look: `docs/superpowers/specs/2026-10-27-mac-redesign-design.md`)

## Global Constraints

- Application id `dev.oxkey.Oxkey`; `minSdk` 29; `compileSdk`/`targetSdk` latest stable installed.
- Location `apps/android/`, single module `app`, Gradle version catalog.
- No `INTERNET` permission. No logging of secrets. `FLAG_SECURE` on the window.
- Database opened read-only via SAF `content://`; bytes passed to `Vault.openBytes(data, password, keyfile)`. `toBytes`/`save` are never called.
- Biometric unlock only for databases opened without a key file.
- Only MIT/Apache-2.0/BSD-style dependencies. UI text in English.
- Format, crypto, edit logic in `core/` only. Core stays platform-neutral (CI is Linux).
- Clipboard clears after 30 s, content flagged sensitive (`ClipDescription.EXTRA_IS_SENSITIVE`).
- Unlock screen stays dark in light mode. Background "Horizont": near-black `#0E0E10`, orange `#F08A4B` glow ~30 % from top centre, ~10 % from bottom edge, slow drift, static when animations are off.
- "New Database…" is hidden.
- Commits: Conventional Commits (`feat(android):`), bodies explain user-visible behavior, end with the Co-Authored-By line. Do not push.

## Review Focus

- Wrong password, truncated file (`garbage.kdbx`), and a missing key file show the Mac message ("Wrong password or key file", "Not a valid KeePass database") and never crash.
- Locking while the entry detail or search is open clears secrets from the UI state; back navigation after lock cannot reveal an entry.
- A `content://` URI whose permission was revoked or whose file was deleted shows "Choose Database…" instead of crashing at launch.
- Biometric key invalidated by a new fingerprint enrolment falls back to the password field and removes the stale stored secret.
- Empty groups, entries with empty title, and the Unicode entry ("Ünïcødé 🔑") render and search correctly.

---

### Task 1: Core for Android and project skeleton

**Files:**
- Create: `scripts/build-android-core.sh`, `apps/android/` (Gradle project: `settings.gradle.kts`, `build.gradle.kts`, `gradle/libs.versions.toml`, `app/build.gradle.kts`, `app/src/main/AndroidManifest.xml`, `MainActivity.kt`)
- Modify: `Makefile` (add `android` target), `.gitignore` (generated bindings and `jniLibs`)
- Test: `apps/android/app/src/androidTest/kotlin/dev/oxkey/CoreSmokeTest.kt`

**Interfaces:**
- Produces: generated Kotlin package `uniffi.oxkey_core` (classes `Vault`, `GroupNode`, `EntrySummary`, `EntryDetail`, `EntryIcon`, `TotpCode`, `VaultException`, function `totp`) in `app/src/main/generated/` (gitignored); `.so` files in `app/src/main/jniLibs/{arm64-v8a,armeabi-v7a,x86_64}/` (gitignored). A Gradle `androidTest` asset source `core/tests/fixtures` so tests read fixtures by name.

- [ ] **Step 1: Install tooling.** `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`, `cargo install cargo-ndk`, install the NDK through Android Studio SDK Manager, export `ANDROID_NDK_HOME`. Verify: `cargo ndk --version` prints a version.
- [ ] **Step 2: Write the failing tests** in `CoreSmokeTest`. `opensFixtureAndListsTree` opens asset `kdbx4-password.kdbx` with password `weakbox-test` via `Vault.openBytes`, asserts `root().children.map { it.name }` contains `"Email"` and `"Banking"`, and `search("Bank").single().title == "Bank Login"`. `wrongPasswordFails` asserts `VaultException.WrongCredentials`. `garbageIsInvalidFile` opens `garbage.kdbx` and asserts `VaultException.InvalidFile`.
- [ ] **Step 3: Run to see it fail.** `cd apps/android && ./gradlew connectedDebugAndroidTest` (emulator or phone attached). Expected: build fails, bindings missing.
- [ ] **Step 4: Implement `scripts/build-android-core.sh`**, mirroring `scripts/build-xcframework.sh`: `cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o apps/android/app/src/main/jniLibs build -p oxkey-core --release`, `cargo build -p uniffi-bindgen --release`, then `target/release/uniffi-bindgen generate <host-built liboxkey_core dylib> --language kotlin --out-dir apps/android/app/src/main/generated`. Idempotent (deletes old output first). The `make android` target runs the script, then `./gradlew assembleDebug`. UniFFI Kotlin needs JNA (`net.java.dev.jna:jna` as `aar`); it is Apache-2.0/LGPL dual licensed, so record that the Apache-2.0 option is used. If the project's licence rules reject it, stop and report.
- [ ] **Step 5: Scaffold the Gradle project** with an empty `MainActivity` showing "Oxkey", no `INTERNET` permission, `FLAG_SECURE` set in `onCreate`.
- [ ] **Step 6: Run tests.** `make android && (cd apps/android && ./gradlew connectedDebugAndroidTest)`. Expected: 3 PASS.
- [ ] **Step 7: Commit** `feat(android): build the core for Android with Kotlin bindings`.

---

### Task 2: Theme and Horizont background

**Files:**
- Create: `app/src/main/kotlin/dev/oxkey/ui/theme/OxkeyTheme.kt`, `ui/theme/Palette.kt`, `ui/HorizonBackground.kt`
- Test: `app/src/test/kotlin/dev/oxkey/ui/theme/PaletteTest.kt`

**Interfaces:**
- Produces: `@Composable fun OxkeyTheme(content: @Composable () -> Unit)`; `object Palette { val accent: Color; val horizonBase: Color; fun groupColors(dark: Boolean): List<Color> }` with 8 muted colours (blue, green, pink, purple, teal, yellow, red, orange; start from `#6AA8E0`, `#6CC492`, `#E07BB0`, `#A18CE6`), light and dark variants; `@Composable fun HorizonBackground(modifier: Modifier = Modifier, content: @Composable BoxScope.() -> Unit)`.

- [ ] **Step 1: Write the failing test** `PaletteTest.eightDistinctColoursPerAppearance`: `Palette.groupColors(true).size == 8` and `distinct().size == 8`, the same for `false`.
- [ ] **Step 2: Run** `./gradlew testDebugUnitTest`. Expected: FAIL (unresolved reference).
- [ ] **Step 3: Implement** `Palette`, `OxkeyTheme` (Material 3 `ColorScheme` with `primary = accent`, own typography: system sans, large bold title style for the database name), `HorizonBackground` (stacked `Brush.radialGradient` layers, centres animated with `rememberInfiniteTransition` over ~10 s ease-in-out; no animation when `Settings.Global.ANIMATOR_DURATION_SCALE == 0f`).
- [ ] **Step 4: Run** unit tests: PASS. Launch on the device and compare with the Mac "Horizont" screen by eye; adjust opacities.
- [ ] **Step 5: Commit** `feat(android): Oxkey theme and Horizont background`.

---

### Task 3: VaultSession and database opening

**Files:**
- Create: `app/src/main/kotlin/dev/oxkey/session/VaultSession.kt`, `session/DatabaseStore.kt`, `session/Messages.kt`
- Test: `app/src/androidTest/kotlin/dev/oxkey/VaultSessionTest.kt`

**Interfaces:**
- Produces:
  - `sealed interface SessionState { object Locked; object Unlocking; data class Unlocked(val root: GroupNode, val recycleBinId: String?) }`
  - `class VaultSession(private val store: DatabaseStore) : ViewModel()` with `val state: StateFlow<SessionState>`, `val errorMessage: StateFlow<String?>`, `val databaseName: StateFlow<String?>`, `fun chooseDatabase(uri: Uri)`, `fun chooseKeyFile(uri: Uri?)`, `fun unlock(password: String)`, `fun lock()`, `fun entry(id: String): EntryDetail?`, `fun search(query: String): List<EntrySummary>`.
  - `class DatabaseStore(context: Context)`: `fun remember(uri: Uri)` (takes the persistable read permission, stores the URI in private prefs), `fun lastUri(): Uri?` (null when the permission is gone or the file is unreadable), `fun read(uri: Uri): ByteArray`, `fun displayName(uri: Uri): String` (file name without `.kdbx`).
  - `fun message(error: Throwable): String` in `Messages.kt` with the exact Mac texts: `"Wrong password or key file"`, `"Not a valid KeePass database"`, `"Could not read or write the file: <message>"`, `"The item no longer exists."`.
- Unlocking runs `Vault.openBytes` off the main thread (`viewModelScope` + `Dispatchers.Default`). A monotonically increasing `attempt` token discards results from a session that was locked or reopened meanwhile (same pattern as the Mac `VaultSession`).

- [ ] **Step 1: Write the failing tests** in `VaultSessionTest`, with fixtures as assets and a temp file `Uri`: `unlockWithPasswordShowsTree` (state `Unlocked`, root children include `Email`), `wrongPasswordKeepsLockedWithMessage` (`"Wrong password or key file"`), `garbageShowsInvalidFile`, `keyFileDatabaseUnlocksWithKeyFile` (`kdbx4-keyfile.kdbx` + `test.keyx`), `lockClearsState` (after `lock()` state is `Locked`, `entry(id)` returns null), `staleUnlockIsDiscarded` (call `unlock`, then `lock()` before it finishes: state stays `Locked`), `revokedUriIsForgotten` (`lastUri()` null after the file is deleted).
- [ ] **Step 2: Run** `connectedDebugAndroidTest`. Expected: FAIL.
- [ ] **Step 3: Implement** the classes above. `search` and `entry` call the core directly. Never keep the password beyond the `openBytes` call.
- [ ] **Step 4: Run** tests: PASS.
- [ ] **Step 5: Commit** `feat(android): open and unlock a database from the file picker`.

---

### Task 4: Unlock screen

**Files:**
- Create: `app/src/main/kotlin/dev/oxkey/ui/UnlockScreen.kt`; update `MainActivity.kt` (hosts `VaultSession`, shows `UnlockScreen` while locked)
- Test: `app/src/androidTest/kotlin/dev/oxkey/UnlockScreenTest.kt` (Compose UI test)

**Interfaces:**
- Consumes: `VaultSession` from Task 3, `HorizonBackground` and `OxkeyTheme` from Task 2.
- Produces: `@Composable fun UnlockScreen(session: VaultSession, onChooseDatabase: () -> Unit, onChooseKeyFile: () -> Unit, biometric: (() -> Unit)?)`. `biometric` null means the button is hidden (wired in Task 5).

Layout per the Mac spec: one centred column. Database name large and bold ("Oxkey" plus a "Choose Database…" button when none is chosen). Capsule chip with file name and "Change". Biometric button 56 dp circle (translucent white fill, thin light border, soft orange halo) labelled "Unlock with fingerprint". Thin divider with "or" only when the button shows. Wide rounded password field with a square accent arrow button at its end (content description "Unlock"); IME action Done submits. Secondary link "Key File…" (shows the chosen file name with a clear button). Error text under the field. A wrong password shakes the field briefly (skipped when animations are off).

- [ ] **Step 1: Write the failing tests:** `arrowIsDisabledWithoutPassword`; `typingPasswordAndImeDoneCallsUnlock` (real session on a fixture); `wrongPasswordShowsErrorUnderField` (text `"Wrong password or key file"` exists); `noBiometricButtonWhenNull` (node with description "Unlock with fingerprint" absent); `noNewDatabaseLink` (text "New Database…" absent).
- [ ] **Step 2: Run** `connectedDebugAndroidTest --tests '*UnlockScreenTest'`. Expected: FAIL.
- [ ] **Step 3: Implement** the screen with `ActivityResultContracts.OpenDocument` (mime `*/*`) for the database and the key file; on pick call `session.chooseDatabase` / `chooseKeyFile`. On launch, `store.lastUri()` is reused so no picker appears.
- [ ] **Step 4: Run** tests: PASS. Manual check on the phone: screenshot, compare with the Mac unlock screen.
- [ ] **Step 5: Commit** `feat(android): unlock screen in the Mac app's look`.

---

### Task 5: Biometric unlock

**Files:**
- Create: `app/src/main/kotlin/dev/oxkey/session/BiometricVault.kt`
- Modify: wiring in `MainActivity.kt`; add an "Unlock with fingerprint next time" toggle under the password field, shown when biometrics are available and no key file is set
- Test: `app/src/androidTest/kotlin/dev/oxkey/BiometricVaultTest.kt`

**Interfaces:**
- Produces: `class BiometricVault(context: Context)` with `fun isAvailable(): Boolean`, `fun hasSecret(uriKey: String): Boolean`, `fun storeSecret(uriKey: String, password: String, activity: FragmentActivity, onDone: (Result<Unit>) -> Unit)`, `fun readSecret(uriKey: String, activity: FragmentActivity, onDone: (Result<String>) -> Unit)`, `fun forget(uriKey: String)`. `uriKey` is the database URI string.
- AES-GCM key in Android Keystore: `setUserAuthenticationRequired(true)`, `setInvalidatedByBiometricEnrollment(true)`, strong biometrics. Ciphertext and IV in private prefs, keyed by `uriKey`. A `KeyPermanentlyInvalidatedException` calls `forget` and reports a failure that the screen turns into the password field with the message "Fingerprint changed. Enter your password."

- [ ] **Step 1: Write the failing tests** for the parts testable without a prompt: `noSecretByDefault`, `forgetRemovesSecret`. Skip prompt-dependent paths with `assumeTrue(isAvailable())`.
- [ ] **Step 2: Run** the tests. Expected: FAIL.
- [ ] **Step 3: Implement** with `androidx.biometric.BiometricPrompt` and `CryptoObject`. After a successful password unlock with the toggle on, call `storeSecret`.
- [ ] **Step 4: Run** tests. Then on the phone: unlock with password, enable the toggle, lock, unlock with fingerprint; enrol an extra fingerprint and confirm the fallback message and the cleared secret.
- [ ] **Step 5: Commit** `feat(android): unlock with fingerprint`.

---

### Task 6: Browse groups, entries and search

**Files:**
- Create: `ui/BrowseScreen.kt`, `ui/EntryRow.kt`, `ui/GroupIcons.kt`, `ui/EntryIconView.kt`
- Test: `app/src/test/kotlin/dev/oxkey/ui/GroupIconsTest.kt`, `app/src/androidTest/kotlin/dev/oxkey/BrowseScreenTest.kt`

**Interfaces:**
- Consumes: `SessionState.Unlocked.recycleBinId` from Task 3.
- Produces:
  - `fun groupSymbol(name: String): GroupSymbol` (enum mapping the Mac keyword table, English and German, case-insensitive, to Material Symbols icons; no match returns `Folder`). Keywords: work/arbeit/job → Briefcase; personal/privat → Person; bank/banking/finance/finanzen → Bank; shopping/einkauf → Cart; email/mail → Envelope; social → Chat; dev/development/code → Code; server/hosting → Server; games/gaming/spiele → Gamepad; travel/reisen → Airplane; home/zuhause → House; wifi/network/netzwerk → Wifi; import → Download.
  - `fun groupColorIndex(name: String): Int` in `0..7`, a stable hash of the name (FNV-1a over UTF-8 bytes, not `hashCode`).
  - `fun entryCount(group: GroupNode): Int` (includes subgroups' entries).
  - `@Composable fun BrowseScreen(session: VaultSession, unlocked: SessionState.Unlocked, onOpenEntry: (String) -> Unit)`: top level shows "All Entries" (all entries outside the recycle bin) plus the root's children as rows with symbol, name and right-aligned count; the recycle bin row comes last in grey without a count; tapping a row opens its entry list; subgroups drill down; a search field filters via `session.search`. An entry row shows the icon (custom icon bytes via `Vault.customIcon`, else a letter tile) and title/username.

- [ ] **Step 1: Write the failing JVM tests** in `GroupIconsTest`: `workMapsToBriefcase` ("Arbeit", "WORK"), `unknownMapsToFolder`, `sameNameSameColour`, `colourIndexInRange` for "Ünïcødé 🔑" and the empty string.
- [ ] **Step 2: Write the failing UI tests** in `BrowseScreenTest` on `kdbx4-password.kdbx`: `allEntriesShowsFiveEntries`, `emailGroupShowsTwoEntries`, `searchBankFindsBankLogin`, `unicodeEntryIsFound` (query "Ünï"), `recycleBinRowIsLastWithoutCount`.
- [ ] **Step 3: Run** both suites. Expected: FAIL.
- [ ] **Step 4: Implement** the files above.
- [ ] **Step 5: Run** both suites: PASS. Visual check on the phone.
- [ ] **Step 6: Commit** `feat(android): browse groups, entries and search`.

---

### Task 7: Entry detail, copy and TOTP

**Files:**
- Create: `ui/EntryDetailScreen.kt`, `session/ClipboardCleaner.kt`
- Test: `app/src/androidTest/kotlin/dev/oxkey/EntryDetailTest.kt`

**Interfaces:**
- Consumes: `VaultSession.entry(id)`; `uniffi.oxkey_core.totp(fields: List<CustomField>, unixTime: ULong): TotpCode?` (fields `code`, `period`, `remaining`).
- Produces: `@Composable fun EntryDetailScreen(session: VaultSession, entryId: String)` showing title, username, password (dots until a reveal toggle), URL, notes, custom fields (protected ones hidden until revealed), and the TOTP code with a countdown ring refreshed every second from `TotpCode.remaining`. `class ClipboardCleaner(context: Context, timeoutMillis: Long = 30_000)` with `fun copySensitive(label: String, text: String)` that sets the clip with `EXTRA_IS_SENSITIVE` and clears it after the timeout only if the clipboard still holds that same text.

- [ ] **Step 1: Write the failing tests:** `passwordHiddenUntilRevealed` (fixture entry "Work Mail"), `revealShowsPassword`, `copyPutsPasswordOnClipboard`, `clipboardClearsAfterTimeout` (short injected timeout), `clipboardNotClearedIfChanged`, `totpEntryShowsSixDigitCode` (no fixture has TOTP: build the test database in the test with `Vault.create` + `saveEntry` + `toBytes`).
- [ ] **Step 2: Run** the tests. Expected: FAIL.
- [ ] **Step 3: Implement** both. The cleaner keeps the copied text only in memory.
- [ ] **Step 4: Run** tests: PASS.
- [ ] **Step 5: Commit** `feat(android): entry details with copy and TOTP`.

---

### Task 8: Auto-lock, hardening, docs

**Files:**
- Create: `session/AutoLock.kt`
- Modify: `MainActivity.kt` (lifecycle and screen-off observation), `README.md` (Features: Android app, view-only; documentation index), `docs/ROADMAP.md` (tick "Build `core` for Android with `cargo-ndk`" and the UniFFI Kotlin bindings item, noting they live in the app module; leave "Jetpack Compose app" open with a note that edit and save are missing)
- Test: `app/src/androidTest/kotlin/dev/oxkey/AutoLockTest.kt`

**Interfaces:**
- Produces: `class AutoLock(session: VaultSession, delayMillis: Long = 30_000)` bound to `ProcessLifecycleOwner`: locks `delayMillis` after the app goes to the background, immediately on `ACTION_SCREEN_OFF`, and cancels the timer when the app returns first.

- [ ] **Step 1: Write the failing tests:** `locksAfterDelayInBackground` (inject 100 ms), `returningBeforeDelayKeepsUnlocked`, `screenOffLocksImmediately`, `lockedStateClearsNavigation` (after lock the entry detail route is gone).
- [ ] **Step 2: Run** the tests. Expected: FAIL.
- [ ] **Step 3: Implement** `AutoLock`; reset navigation state when `SessionState` becomes `Locked`; confirm the merged manifest has no `INTERNET` permission (`./gradlew :app:processDebugMainManifest`, then grep).
- [ ] **Step 4: Update the docs** as listed. Run `make notices` only if a Cargo dependency changed (none expected).
- [ ] **Step 5: Run everything:** `make test` (existing suites unaffected), `make android`, `connectedDebugAndroidTest`, `testDebugUnitTest`. Expected: all PASS.
- [ ] **Step 6: Install on the Nothing Phone 3a and walk through:** pick database, wrong password, right password, enable fingerprint, lock, fingerprint unlock, browse, search, copy, TOTP, 30 s in the background locks, the recents thumbnail is blank.
- [ ] **Step 7: Commit** `feat(android): auto-lock and docs`. Merge into `main` with `git merge --ff-only` only after asking the user. Do not push.
