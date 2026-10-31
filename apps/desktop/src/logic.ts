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
