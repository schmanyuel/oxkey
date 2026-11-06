import test from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { readFileSync, existsSync } from "node:fs";

const require = createRequire(import.meta.url);
const { WasmVault } = require("../../target/wasm/oxkey_core_wasm.js");
const fixture = new URL("../../core/tests/fixtures/kdbx4-password.kdbx", import.meta.url);

const countEntries = (g) =>
  (g.entries?.length ?? 0) + (g.children ?? []).reduce((n, c) => n + countEntries(c), 0);

test("opens kdbx4 with password", () => {
  const t0 = performance.now();
  const v = WasmVault.open(new Uint8Array(readFileSync(fixture)), "weakbox-test");
  console.log(`open time: ${Math.round(performance.now() - t0)} ms`);
  const root = JSON.parse(v.tree());
  assert.deepEqual(root.children.map((c) => c.name), ["Email", "Banking"]);
  assert.equal(countEntries(root), 5);
});

test("wrong password throws a string", () => {
  assert.throws(() => WasmVault.open(new Uint8Array(readFileSync(fixture)), "nope"), (e) => typeof e === "string");
});

const fx = (n) => new Uint8Array(readFileSync(new URL(`../../core/tests/fixtures/${n}`, import.meta.url)));
const names = (v) => JSON.parse(v.tree()).children.map((c) => c.name);

test("wrong password message equals native VaultError text", () => {
  // core/src/error.rs: WrongCredentials = "wrong password or key file"
  assert.throws(() => WasmVault.open(fx("kdbx4-password.kdbx"), "nope"), (e) => e === "wrong password or key file");
});

test("garbage throws a string, no abort", () => {
  assert.throws(() => WasmVault.open(fx("garbage.kdbx"), "weakbox-test"), (e) => typeof e === "string");
});

test("kdbx3 opens", () => {
  assert.deepEqual(names(WasmVault.open(fx("kdbx3.kdbx"), "weakbox-test")), ["Email", "Banking"]);
});

test("kdbx40-keepassxc opens", () => {
  const root = JSON.parse(WasmVault.open(fx("kdbx40-keepassxc.kdbx"), "weakbox-test").tree());
  assert.ok(root.children.length > 0 || root.entries.length > 0);
});

const realistic = new URL("../../target/wasm/realistic.kdbx", import.meta.url);
test("realistic KDF open (Argon2id 64 MiB, 10 it, 4 lanes)", { skip: !existsSync(realistic) && "target/wasm/realistic.kdbx missing (run make wasm)" }, () => {
  const data = new Uint8Array(readFileSync(realistic));
  const t0 = performance.now();
  WasmVault.open(data, "weakbox-test");
  console.log(`realistic open time: ${Math.round(performance.now() - t0)} ms`);
});
