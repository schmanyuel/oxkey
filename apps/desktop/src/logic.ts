// Pure helpers (no imports, erasable TypeScript only) so `node --test` can run logic.test.mjs.

export interface CustomField { key: string; value: string; protected: boolean }
export interface Draft {
  id: string | null;
  title: string;
  username: string;
  password: string;
  url: string;
  notes: string;
  custom_fields: CustomField[];
  tags: string[];
}
const STANDARD = ["title", "username", "password", "url", "notes"];

/** Splits on `,` and `;`, trims, drops empties and case-insensitive duplicates. */
export function splitTags(text: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const t of text.split(/[,;]/).map((s) => s.trim())) {
    if (t && !seen.has(t.toLowerCase())) {
      seen.add(t.toLowerCase());
      out.push(t);
    }
  }
  return out;
}

/** Returns an error text for the first invalid custom field name, or null. */
export function validateFields(fields: CustomField[]): string | null {
  const seen = new Set<string>();
  for (const f of fields) {
    const k = f.key.trim();
    if (!k) return "Every custom field needs a name.";
    if (STANDARD.includes(k.toLowerCase())) return `“${k}” is already a standard field.`;
    if (seen.has(k)) return `There are two custom fields named “${k}”.`;
    seen.add(k);
  }
  return null;
}

export function buildDraft(d: Draft, tagText: string): Draft {
  return {
    ...d,
    title: d.title.trim(),
    custom_fields: d.custom_fields.map((f) => ({ ...f, key: f.key.trim() })),
    tags: splitTags(tagText),
  };
}

type Node<T> = { id: string; name: string; children: T[]; entries: unknown[] };

export function findGroup<T extends Node<T>>(g: T, id: string): T | null {
  if (g.id === id) return g;
  for (const c of g.children) {
    const hit = findGroup(c, id);
    if (hit) return hit;
  }
  return null;
}

/** Every entry under `g`, optionally skipping one subtree (the recycle bin). */
export function allEntries<T extends Node<T>>(g: T, skipId?: string): T["entries"] {
  if (g.id === skipId) return [];
  return [...g.entries, ...g.children.flatMap((c) => allEntries(c, skipId))];
}

/** Automatic sections next to "All Entries": every non-bin entry that has a passkey or an SSH key. */
export const SMART = {
  passkeys: { title: "Passkeys", icon: "key", has: (e: { has_passkey: boolean; has_ssh_key: boolean }) => e.has_passkey },
  sshkeys: { title: "SSH Keys", icon: "server", has: (e: { has_passkey: boolean; has_ssh_key: boolean }) => e.has_ssh_key },
} as const;
export type SmartId = keyof typeof SMART;
export const isSmart = (id: string): id is SmartId => id in SMART;

/** Entry id -> the group it sits in (for the group chip in All Entries and search results). */
export function entryGroups<T extends Node<T>>(g: T, out = new Map<string, { id: string; name: string }>()) {
  for (const e of g.entries as { id: string }[]) out.set(e.id, { id: g.id, name: g.name });
  g.children.forEach((c) => entryGroups(c, out));
  return out;
}

export function groupIds<T extends Node<T>>(g: T): Set<string> {
  const ids = new Set([g.id]);
  g.children.forEach((c) => groupIds(c).forEach((i) => ids.add(i)));
  return ids;
}

/** The recycle bin group, matched by the id the core reports (never by name). */
export function findBin<T extends Node<T>>(root: T, binId: string | null): T | null {
  return binId ? findGroup(root, binId) : null;
}

/** True when the form differs from the entry it started from (tags compared after normalising). */
export function draftChanged(initial: Draft, current: Draft, tagText: string): boolean {
  return JSON.stringify(buildDraft(initial, initial.tags.join(", "))) !== JSON.stringify(buildDraft(current, tagText));
}

export function formatSize(n: number): string {
  return n < 1024 ? `${n} B` : n < 1048576 ? `${(n / 1024).toFixed(1)} KB` : `${(n / 1048576).toFixed(1)} MB`;
}

export type GroupSymbol =
  | "briefcase" | "person" | "bank" | "cart" | "mail" | "chat" | "code" | "server"
  | "gamepad" | "plane" | "house" | "wifi" | "download" | "folder";

// Same keyword rules as the Mac app's GroupStyle.swift (English and German).
const RULES: [GroupSymbol, string[]][] = [
  ["briefcase", ["work", "arbeit", "job", "office", "büro"]],
  ["person", ["personal", "privat", "private", "persönlich"]],
  ["bank", ["bank", "finance", "finanzen", "money", "geld"]],
  ["cart", ["shop", "einkauf"]],
  ["mail", ["email", "mail"]],
  ["chat", ["social", "chat", "messenger"]],
  ["code", ["dev", "code", "github", "programming"]],
  ["server", ["server", "hosting", "cloud"]],
  ["gamepad", ["game", "gaming", "spiele"]],
  ["plane", ["travel", "reisen", "urlaub"]],
  ["house", ["home", "zuhause", "haus", "family", "familie"]],
  ["wifi", ["wifi", "wlan", "network", "netzwerk", "router"]],
  ["download", ["import"]],
];

export function groupSymbol(name: string): GroupSymbol {
  const words = name.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  return RULES.find(([, kws]) => words.some((w) => kws.some((k) => w.startsWith(k))))?.[0] ?? "folder";
}

/** FNV-1a 32-bit of the lowercased name mod 8: the group's colour slot, as on the Mac. */
export function groupColorIndex(name: string): number {
  let h = 2166136261;
  for (const b of new TextEncoder().encode(name.toLowerCase())) h = Math.imul(h ^ b, 16777619) >>> 0;
  return h % 8;
}

/** Every group an entry can move to (the Recycle Bin and what is inside it excluded), as "Parent / Child". */
export function groupPaths<T extends Node<T>>(root: T, binId: string | null): { id: string; label: string }[] {
  const out: { id: string; label: string }[] = [];
  const walk = (g: T, path: string) => {
    if (g.id === binId) return;
    out.push({ id: g.id, label: path });
    g.children.forEach((c) => walk(c, `${path} / ${c.name}`));
  };
  walk(root, root.name);
  return out;
}

/** Names of the fields that differ between two versions of an entry. */
export function changedFields(
  a: { title: string; username: string; password: string; url: string; notes: string; tags: string[]; custom_fields: { key: string; value: string }[] },
  b: typeof a,
): string[] {
  const out: string[] = [];
  if (a.title !== b.title) out.push("Title");
  if (a.username !== b.username) out.push("Username");
  if (a.password !== b.password) out.push("Password");
  if (a.url !== b.url) out.push("URL");
  if (a.notes !== b.notes) out.push("Notes");
  if (a.tags.join("\n") !== b.tags.join("\n")) out.push("Tags");
  const fa = JSON.stringify(a.custom_fields.map((f) => [f.key, f.value]));
  if (fa !== JSON.stringify(b.custom_fields.map((f) => [f.key, f.value]))) out.push("Custom fields");
  return out;
}
