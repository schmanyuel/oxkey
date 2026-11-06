import test from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";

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
