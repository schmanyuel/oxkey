# WASM Core Spike Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prove `oxkey-core` opens a real KDBX 4 file, matches URLs and computes TOTP in WebAssembly, run from Node.

**Architecture:** New workspace member `core-wasm/` (cdylib, `wasm-bindgen`) depends on `oxkey-core` unchanged. Rust records already derive `serde::Serialize`, so the wrapper returns JSON strings, no extra binding crate. The getrandom WASM backends live in `core-wasm`, so `core/` stays untouched and platform-neutral.

**Tech Stack:** Rust, `wasm-bindgen` 0.2.129 (matches the CLI), `wasm32-unknown-unknown`, Node `node:test`.

**Spec:** `docs/ROADMAP.md`, section "Self-hosted sync server + browser extension" (items "Core bytes API", "Core for WASM").

## Global Constraints

- Clean-room, GPL-3.0; only MIT, Apache-2.0, BSD style licenses. `wasm-bindgen` is MIT/Apache-2.0. Run `make notices` after the lockfile changes.
- Format, crypto and edit logic stay in `core/`. `core-wasm` only converts types.
- `default-members` stays `["core", "uniffi-bindgen"]`; Linux CI must not need the wasm target.
- Branch `feat/wasm-core`, Conventional Commits. No push without asking.

## Review Focus

- Wrong password: expect a thrown error with the `VaultError` text, not a panic or abort.
- KDBX 3.1 file (`kdbx3.kdbx`): opens, same as native.
- Garbage bytes (`garbage.kdbx`): throws, no panic.
- Argon2 with `lanes > 1`: `rust-argon2` `ThreadMode::Parallel` spawns threads, which panic on wasm32. Check the fixture's lanes first. Highest risk of the spike.
- Open time of a 64 MiB Argon2id database: report the number, no pass/fail.

## File Structure

- `core-wasm/Cargo.toml`: cdylib, deps `oxkey-core`, `wasm-bindgen`, `serde_json`, `getrandom` 0.4 (`wasm_js`), `getrandom` 0.2 as `getrandom_02` (`js`).
- `core-wasm/src/lib.rs`: `WasmVault` wrapper plus `totp_code`.
- `core-wasm/tests/node.test.mjs`: Node tests against `core/tests/fixtures/`.
- `.cargo/config.toml`: `--cfg getrandom_backend="wasm_js"` for the wasm target.
- `Makefile`: target `wasm` (build, `wasm-bindgen --target nodejs` into `target/wasm/`, run the Node tests).
- Revert the spike lines appended to `core/Cargo.toml`.

---

### Task 1: Branch and build skeleton

**Files:**
- Modify: `core/Cargo.toml` (revert the WASM spike block), `Cargo.toml` (add member `core-wasm`)
- Create: `core-wasm/Cargo.toml`, `core-wasm/src/lib.rs`, `.cargo/config.toml`

**Interfaces:**
- Produces: crate `oxkey-core-wasm`, compiles for `wasm32-unknown-unknown`.

- [ ] **Step 1:** `git switch -c feat/wasm-core`; `git checkout core/Cargo.toml`.
- [ ] **Step 2:** Create `core-wasm` with the deps above and an empty `lib.rs`; add it to `members`. Move the two getrandom lines from the spike here.
- [ ] **Step 3:** Run `cargo check -p oxkey-core-wasm --target wasm32-unknown-unknown`. Expected: `Finished`.
- [ ] **Step 4:** Run `cargo check` (host, default members). Expected: `Finished`, wasm crate not built.
- [ ] **Step 5:** Commit `chore(core): add core-wasm crate skeleton`.

### Task 2: Wrapper plus Node harness (open + tree)

**Files:**
- Modify: `core-wasm/src/lib.rs`, `Makefile`
- Create: `core-wasm/tests/node.test.mjs`

**Interfaces:**
- Produces (JS names): `WasmVault.open(data: Uint8Array, password: string): WasmVault` (throws `string` on error), `tree(): string` (JSON of `GroupNode`), `entriesForUrl(url: string): string` (JSON of `EntrySummary[]`), `entry(id: string): string` (JSON of `EntryDetail`).
- Consumes: `Vault::open_bytes(data, Some(password), None)`, `Vault::tree`, `Vault::entries_for_url`, `Vault::entry`.

- [ ] **Step 1:** Write failing test `opens kdbx4 with password`: read `kdbx4-password.kdbx`, open with the password used in `core/tests/open.rs`, assert the root group name of `JSON.parse(v.tree())` equals the native test's expected root.
- [ ] **Step 2:** Add `make wasm`: `cargo build -p oxkey-core-wasm --target wasm32-unknown-unknown --release`, `wasm-bindgen --target nodejs --out-dir target/wasm <wasm>`, `node --test core-wasm/tests`. Needs `cargo install wasm-bindgen-cli --version 0.2.129`. Run it. Expected: FAIL, `WasmVault` missing.
- [ ] **Step 3:** Implement `WasmVault` (`#[wasm_bindgen]`, holds `Arc<Vault>`; map `VaultError` to `JsValue::from_str(&e.to_string())`).
- [ ] **Step 4:** Run `make wasm`. Expected: PASS, or a panic. A panic is a spike finding: write it into Findings below and fix in Task 3.
- [ ] **Step 5:** Commit `feat(core): wasm wrapper opens a vault from bytes`.

### Task 3: Runtime problems and error paths

**Files:**
- Modify: `core-wasm/tests/node.test.mjs`, `core-wasm/src/lib.rs`; `core/` only if a fix is unavoidable and platform-neutral.

- [ ] **Step 1:** Add tests: `wrong password throws` (message equals native `VaultError` text), `garbage throws`, `kdbx3 opens`, `kdbx40-keepassxc opens`.
- [ ] **Step 2:** Run `make wasm`. Note each failure.
- [ ] **Step 3:** Fix the Argon2 `lanes > 1` thread panic if it shows. Options in order: (a) fixtures use lanes 1, so only document the limit; (b) change the thread mode through the keepass crate; (c) `[patch]` with a fork. Ask the user before (c).
- [ ] **Step 4:** Run `make wasm`. Expected: all PASS.
- [ ] **Step 5:** Commit `fix(core): wasm open paths`.

### Task 4: URL matching and TOTP

**Files:**
- Modify: `core-wasm/src/lib.rs`, `core-wasm/tests/node.test.mjs`

**Interfaces:**
- Produces: `totp_code(fields_json: string, unix_time: number): string` (JSON of `Option<TotpCode>`, or throws).
- Consumes: `oxkey_core::totp(Vec<CustomField>, u64)`.

- [ ] **Step 1:** Write failing tests: `entriesForUrl matches the native result` (same fixture URL as the native tests in `core/tests/`), `totp matches a known vector` (RFC 6238 secret `GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ`, time 59).
- [ ] **Step 2:** Run. Expected: FAIL, `totp_code` missing.
- [ ] **Step 3:** Implement `totp_code`.
- [ ] **Step 4:** Run. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): wasm entriesForUrl and totp`.

### Task 5: Timing, docs, license check

**Files:**
- Modify: `docs/ROADMAP.md`, `THIRD_PARTY_NOTICES.md`

- [ ] **Step 1:** In the Node test, print the open time for `kdbx4-password.kdbx` and record it under Findings.
- [ ] **Step 2:** Run `make notices`; commit the result if it changes.
- [ ] **Step 3:** Run `cargo test -p oxkey-core` and `make wasm`. Expected: both green.
- [ ] **Step 4:** ROADMAP: under "Core for WASM" add one line with the result (compiles, tested in Node, open time, limits). Leave the item unticked until a browser worker run is verified.
- [ ] **Step 5:** Commit `docs: record WASM core spike result`; `git merge --ff-only` into `main` after the user agrees.

## Findings (fill in during the spike)

- getrandom: 0.2 needs `js`, 0.4 needs `wasm_js` plus `--cfg getrandom_backend="wasm_js"`. Compiles.
- Open time (Node, kdbx4-password.kdbx, release build): ~39 ms. Open + tree work in wasm with no panic (Task 2).
- Argon2 lanes / threads: no panic. Fixtures (Argon2d, 1 MiB, 50 it, 4 lanes) and the realistic file (Argon2id, 64 MiB, 10 it, 4 lanes) open fine in wasm; no thread fix needed. Reason: keepass 0.17 `crypt/kdf.rs` forces `ThreadMode::Sequential` on wasm32, so the risk is closed structurally.
- Realistic open time (Node, Argon2id 64 MiB, 10 it, 4 lanes, release): ~590 ms (vs ~39-62 ms for the 1 MiB fixture). Error paths (wrong password text equals native, garbage, KDBX 3.1, KDBX 4.0 KeePassXC) pass.
- `Times::now()` (chrono) on wasm: edit paths only; the read-only spike does not reach it. chrono `wasmbind` is already on (js-sys via zxcvbn's default features), so `now()` is not the blocker; untested at runtime.
- `calibrate_iterations` (`core/src/vault.rs`) uses `Instant::now()`, which panics on wasm32-unknown-unknown: the real blocker for create/edit in WASM. Not in this spike.
