import { invoke } from "@tauri-apps/api/core";

// Mirrors the serde output of oxkey-core's records (core/src/model.rs) and the session errors.
export type EntryIcon = { Builtin: { index: number } } | { Custom: { id: string } };

export interface EntrySummary {
  id: string;
  title: string;
  username: string;
  url: string;
  icon: EntryIcon;
  has_totp: boolean;
}

export interface GroupNode {
  id: string;
  name: string;
  icon: EntryIcon;
  children: GroupNode[];
  entries: EntrySummary[];
}

export interface ApiError {
  kind: string;
  message: string;
}

export const api = {
  unlock: (path: string, password: string | null, keyfile: string | null) =>
    invoke<GroupNode>("unlock", { path, password, keyfile }),
  lock: () => invoke<void>("lock_database"),
  tree: () => invoke<GroupNode>("tree"),
  search: (query: string) => invoke<EntrySummary[]>("search", { query }),
  save: () => invoke<{ tree: GroupNode | null }>("save"),
  isDirty: () => invoke<boolean>("is_dirty"),
};
