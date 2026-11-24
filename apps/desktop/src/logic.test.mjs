import test from "node:test";
import assert from "node:assert/strict";
import { splitTags, validateFields, allEntries, findBin, buildDraft, draftChanged, groupSymbol, groupColorIndex, changedFields, groupPaths, entryGroups } from "./logic.ts";

test("splitTags trims, splits on , and ; and dedupes", () => {
  assert.deepEqual(splitTags(" a, B;b ;; c "), ["a", "B", "c"]);
});

test("validateFields rejects empty, standard and duplicate names", () => {
  assert.match(validateFields([{ key: " ", value: "", protected: false }]), /needs a name/);
  assert.match(validateFields([{ key: "Password", value: "", protected: false }]), /standard/);
  const f = { key: "x", value: "", protected: false };
  assert.match(validateFields([f, f]), /two custom fields/);
  assert.equal(validateFields([f]), null);
});

test("tree helpers skip the bin", () => {
  const bin = { id: "b", name: "Recycle Bin", children: [], entries: [3] };
  const root = { id: "r", name: "db", children: [{ id: "g", name: "g", children: [], entries: [2] }, bin], entries: [1] };
  assert.deepEqual(allEntries(root, "b"), [1, 2]);
  assert.equal(findBin(root, "b"), bin);
  assert.equal(findBin(root, null), null);
  const decoy = { id: "d", name: "Recycle Bin", children: [], entries: [] };
  assert.equal(findBin({ ...root, children: [decoy, bin] }, "b"), bin);
});

test("buildDraft normalises names and tags", () => {
  const d = buildDraft({ id: null, title: " t ", username: "", password: "", url: "", notes: "", custom_fields: [{ key: " k ", value: "v", protected: true }], tags: [] }, "x;y");
  assert.equal(d.title, "t");
  assert.equal(d.custom_fields[0].key, "k");
  assert.deepEqual(d.tags, ["x", "y"]);
});

test("draftChanged ignores tag formatting but sees edits", () => {
  const d = { id: "1", title: "t", username: "", password: "", url: "", notes: "", custom_fields: [], tags: ["a", "b"] };
  assert.equal(draftChanged(d, d, "a;  b"), false);
  assert.equal(draftChanged(d, { ...d, notes: "x" }, "a, b"), true);
  assert.equal(draftChanged(d, d, "a, c"), true);
});

test("group style follows the Mac rules", () => {
  assert.equal(groupSymbol("Arbeit"), "briefcase");
  assert.equal(groupSymbol("My Bank Accounts"), "bank");
  assert.equal(groupSymbol("Misc"), "folder");
  assert.equal(groupColorIndex("Banking"), groupColorIndex("banking"));
  assert.ok(groupColorIndex("x") >= 0 && groupColorIndex("x") < 8);
  // FNV-1a("a") = 0xE40C292C
  assert.equal(groupColorIndex("a"), 0xe40c292c % 8);
});

test("changedFields names what differs", () => {
  const a = { title: "A", username: "u", password: "p", url: "", notes: "", tags: [], custom_fields: [] };
  assert.deepEqual(changedFields(a, a), []);
  assert.deepEqual(changedFields(a, { ...a, password: "q", tags: ["x"] }), ["Password", "Tags"]);
});
test("groupPaths skips the recycle bin", () => {
  const g = (id, name, children = []) => ({ id, name, children, entries: [] });
  const root = g("r", "Vault", [g("a", "Bank", [g("c", "Cards")]), g("bin", "Recycle Bin", [g("x", "Old")])]);
  assert.deepEqual(groupPaths(root, "bin").map((x) => x.label), ["Vault", "Vault / Bank", "Vault / Bank / Cards"]);
});
