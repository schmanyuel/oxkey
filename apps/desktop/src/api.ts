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
  has_passkey: boolean;
  has_ssh_key: boolean;
}

export interface GroupNode {
  id: string;
  name: string;
  icon: EntryIcon;
  children: GroupNode[];
  entries: EntrySummary[];
}

export interface CustomField { key: string; value: string; protected: boolean }
export interface AttachmentInfo { name: string; size: number }

/** The private key never reaches the webview (the backend clears it). */
export interface Passkey {
  relying_party: string;
  username: string;
  credential_id: string;
  user_handle: string;
  public_key: string | null;
  private_key: string;
}

export interface EntryDetail {
  id: string;
  group_id: string;
  title: string;
  username: string;
  password: string;
  url: string;
  notes: string;
  custom_fields: CustomField[];
  tags: string[];
  icon: EntryIcon;
  attachments: AttachmentInfo[];
  passkey: Passkey | null;
  /** The TOTP settings stay in Rust: the detail only says whether there are any. */
  has_totp: boolean;
}

export interface EntryDraft {
  id: string | null;
  title: string;
  username: string;
  password: string;
  url: string;
  notes: string;
  /** Some = replaces the complete list, null = unchanged. */
  custom_fields: CustomField[] | null;
  tags: string[] | null;
}

export interface ApiError { kind: string; message: string }
export type SessionState = "locked" | "unlocking" | "unlocked";
/** What every edit command returns. */
export interface Edited<T> { value: T; tree: GroupNode; dirty: boolean }
export interface Saved { tree: GroupNode | null }
export type CopyTarget = "username" | "password" | "url" | "totp" | { custom: string };

export type ImportField =
  | "Ignore" | "Title" | "Username" | "Password" | "Url" | "Notes" | "Otp" | "Group" | "Tags" | "Custom"
  | "ProtectedCustom";
export interface CsvTable { headers: string[]; rows: string[][]; mapping: ImportField[]; warnings: string[] }
export interface ImportResult { group_id: string; entries: number }
export interface AuditReport { weak: EntrySummary[]; reused: { entries: EntrySummary[] }[] }
export interface BreachHit { entry_id: string; count: number }

export interface BrowserSettings {
  enabled: boolean;
  pairings: { id: string; browser: string; paired: number }[];
}

export interface TotpCode { code: string; period: number; remaining: number }
export interface Generated { password: string; entropy_bits: number }
export interface Prefs { database: string | null; keyfile: string | null; recent: { database: string; keyfile: string | null }[] }
export interface PasswordOptions {
  length: number; lowercase: boolean; uppercase: boolean; digits: boolean; symbols: boolean; excludeAmbiguous: boolean;
}

export interface Settings {
  idle_lock_secs: number;
  autosave: boolean;
  download_icons: boolean;
  clipboard_clear_secs: number;
  quick_shortcut: string;
}

export interface HistoryVersion { index: number; modified: number | null; entry: EntryDetail }

export const api = {
  state: () => invoke<SessionState>("state"),
  unlock: (path: string, password: string | null, keyfile: string | null) =>
    invoke<GroupNode>("unlock", { path, password, keyfile }),
  createDatabase: (path: string, password: string, keyfile: string | null, customer: boolean) =>
    invoke<GroupNode>("create_database", { path, password, keyfile, customer }),
  saveOnly: () => invoke<boolean | null>("get_save_only"),
  setSaveOnly: (on: boolean) => invoke<Edited<null>>("set_save_only", { on }),
  settings: () => invoke<Settings>("get_settings"),
  setSettings: (settings: Settings) => invoke<Settings>("set_settings", { new: settings }),
  lastDatabase: () => invoke<Prefs>("last_database"),
  totp: (id: string) => invoke<TotpCode | null>("totp", { id }),
  generatePassword: (o: PasswordOptions) => invoke<Generated>("generate_password", { ...o }),
  generatePassphrase: (words: number, separator: string) => invoke<Generated>("generate_passphrase", { words, separator }),
  customIcon: (id: string) => invoke<string>("custom_icon", { id }),
  saveAttachment: (id: string, name: string, path: string) => invoke<void>("save_attachment", { id, name, path }),
  addAttachment: (id: string, path: string) => invoke<Edited<null>>("add_attachment", { id, path }),
  setEntryIcon: (id: string, icon: EntryIcon) => invoke<Edited<null>>("set_entry_icon", { id, icon }),
  /** Contacts the site (the only network access of the app); returns a base64 PNG. */
  fetchFavicon: (url: string) => invoke<string>("fetch_favicon", { url }),
  setEntryIconPng: (id: string, png: string) => invoke<Edited<string>>("set_entry_icon_png", { id, png }),
  setGroupIcon: (id: string, icon: EntryIcon) => invoke<Edited<null>>("set_group_icon", { id, icon }),
  setEntryIconImage: (id: string, path: string) => invoke<Edited<string>>("set_entry_icon_image", { id, path }),
  removeAttachment: (id: string, name: string) => invoke<Edited<null>>("remove_attachment", { id, name }),
  lock: (discard = false) => invoke<void>("lock_database", { discard }),
  browserIntegration: () => invoke<BrowserSettings>("browser_integration"),
  setBrowserIntegration: (enabled: boolean) => invoke<void>("set_browser_integration", { enabled }),
  removePairing: (id: string) => invoke<void>("remove_pairing", { id }),
  forceQuit: () => invoke<void>("force_quit"),
  tree: () => invoke<GroupNode>("tree"),
  search: (query: string) => invoke<EntrySummary[]>("search", { query }),
  entry: (id: string) => invoke<EntryDetail>("entry", { id }),
  save: () => invoke<Saved>("save"),
  recycleBinId: () => invoke<string | null>("recycle_bin_id"),
  readImport: (path: string) => invoke<CsvTable>("read_import", { path }),
  importCsv: (parentId: string, groupName: string, table: CsvTable) =>
    invoke<Edited<ImportResult>>("import_csv", { parentId, groupName, table }),
  audit: () => invoke<AuditReport>("audit"),
  breachPrefixes: () => invoke<string[]>("breach_prefixes"),
  breachMatches: (prefix: string, response: string) => invoke<BreachHit[]>("breach_matches", { prefix, response }),
  isDirty: () => invoke<boolean>("is_dirty"),
  /** `totp`: a secret key or otpauth:// URI sets the one-time code, "" removes it, null keeps it. */
  saveEntry: (groupId: string, draft: EntryDraft, totp: string | null = null) =>
    invoke<Edited<string>>("save_entry", { groupId, draft, totp }),
  entryHistory: (id: string) => invoke<HistoryVersion[]>("entry_history", { id }),
  restoreVersion: (id: string, index: number) => invoke<Edited<null>>("restore_version", { id, index }),
  moveToGroup: (id: string, groupId: string) => invoke<Edited<null>>("move_to_group", { id, groupId }),
  saveCopy: (path: string) => invoke<void>("save_copy", { path }),
  changeCredentials: (password: string | null, keyfile: string | null) =>
    invoke<void>("change_credentials", { password, keyfile }),
  needsFormatUpgrade: () => invoke<boolean>("needs_format_upgrade"),
  upgradeFormat: () => invoke<Edited<null>>("upgrade_format"),
  readQrFile: (path: string) => invoke<string>("read_qr_file", { path }),
  readQrClipboard: () => invoke<string>("read_qr_clipboard"),
  checkTotp: (input: string) => invoke<void>("check_totp", { input }),
  deleteEntry: (id: string) => invoke<Edited<null>>("delete_entry", { id }),
  restore: (id: string) => invoke<Edited<string>>("restore", { id }),
  emptyRecycleBin: () => invoke<Edited<null>>("empty_recycle_bin"),
  createGroup: (parentId: string, name: string) =>
    invoke<Edited<string>>("create_group", { parentId, name }),
  renameGroup: (id: string, name: string) => invoke<Edited<null>>("rename_group", { id, name }),
  deleteGroup: (id: string) => invoke<Edited<null>>("delete_group", { id }),
  /** Rust copies the value to the clipboard (and clears it later); the secret never passes through JS. */
  copyField: (id: string, field: CopyTarget) => invoke<void>("copy_field", { id, field }),
};

/** Tauri rejects with the serialized ApiError; anything else is wrapped. */
export function errorOf(e: unknown): ApiError {
  if (e && typeof e === "object" && "message" in e) {
    const x = e as { kind?: string; message: unknown };
    return { kind: x.kind ?? "internal", message: String(x.message) };
  }
  return { kind: "internal", message: String(e) };
}

export function unlockMessage(e: ApiError): string {
  switch (e.kind) {
    case "wrong_credentials": return "Wrong password or key file.";
    case "invalid_file": return "This is not a valid KDBX file.";
    case "changed_on_disk": return "The file changed on disk since it was opened.";
    default: return e.message;
  }
}
