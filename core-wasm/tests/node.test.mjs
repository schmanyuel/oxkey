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

const bank = () => {
  const v = WasmVault.open(fx("kdbx4-password.kdbx"), "weakbox-test");
  const find = (g) => g.entries?.find((e) => e.title === "Bank Login") ?? (g.children ?? []).map(find).find(Boolean);
  const s = find(JSON.parse(v.tree()));
  return { v, s, d: JSON.parse(v.entry(s.id)) };
};
const titles = (v, url) => JSON.parse(v.entriesForUrl(url)).map((e) => e.title);

test("entry(id) returns Bank Login detail like native open.rs", () => {
  const { d } = bank();
  assert.equal(d.username, "alice");
  assert.equal(d.password, "bank-pass-3");
  const pin = d.custom_fields.find((f) => f.key === "PIN");
  assert.equal(pin.value, "4242");
  assert.equal(pin.protected, true);
});

// Native tests (core/tests/autofill.rs) build entries at runtime; the wasm wrapper is read-only,
// so the fixture's Bank Login URL is used. Same rules: host + parent domains, ports, scheme.
test("entriesForUrl matches host and distinguishes ports", () => {
  const { v, d } = bank();
  const u = new URL(d.url.includes("://") ? d.url : `https://${d.url}`);
  assert.deepEqual(titles(v, u.href), ["Bank Login"]);
  assert.deepEqual(titles(v, `https://${u.hostname}:5005/`), []);
  assert.deepEqual(titles(v, `ftp://${u.hostname}`), []);
  assert.deepEqual(titles(v, ""), []);
  assert.deepEqual(titles(v, "https://unrelated.invalid/"), []);
});

const { totp_code } = require("../../target/wasm/oxkey_core_wasm.js");
const otp = (secret) => JSON.stringify([{ key: "otp", value: `otpauth://totp/x?secret=${secret}`, protected: true }]);

test("totp matches RFC 6238 vector", () => {
  const r = JSON.parse(totp_code(otp("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"), 59));
  assert.equal(r.code, "287082");
  assert.equal(r.period, 30);
  assert.equal(r.remaining, 1);
});

test("totp without otp field is null; bad input throws string", () => {
  assert.equal(totp_code("[]", 59), "null");
  for (const t of [-1, NaN, Infinity]) assert.throws(() => totp_code("[]", t), (e) => typeof e === "string");
  assert.throws(() => totp_code("nope", 59), (e) => typeof e === "string");
});

test("create makes a database in wasm that exports and reopens", () => {
  const v = WasmVault.create("Family", "weakbox-test");
  assert.equal(JSON.parse(v.tree()).name, "Family");
  const bytes = v.exportBytes();
  assert.ok(bytes instanceof Uint8Array && bytes.length > 0);
  const again = WasmVault.open(bytes, "weakbox-test");
  assert.equal(JSON.parse(again.tree()).name, "Family");
});

test("create without a password throws a string", () => {
  assert.throws(() => WasmVault.create("Family", ""), (e) => typeof e === "string");
});
