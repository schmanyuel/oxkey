// Dev-only: fakes every Tauri command against an in-memory vault so the UI can be previewed in a
// plain browser (`npm run dev`, open /?mock). Password "demo" unlocks; add &failsave to make saves fail.
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { CustomField, EntryDetail, EntryDraft, GroupNode } from "./api";

interface E extends Omit<EntryDetail, "has_totp"> { totp: boolean }
interface G { id: string; name: string; parent: string | null }

const icon = { Builtin: { index: 0 } };
const e = (id: string, group_id: string, title: string, username: string, password: string, url: string, extra: Partial<E> = {}): E => ({
  id, group_id, title, username, password, url, notes: "", custom_fields: [], tags: [], icon, attachments: [], passkey: null, totp: false, ...extra,
});

export async function install() {
  let locked = true;
  let mockBrowser = false;
  let mockSettings = { idle_lock_secs: 300, autosave: true, download_icons: true, clipboard_clear_secs: 30, quick_shortcut: "Ctrl+Shift+Space" };
  let dirty = false;
  let n = 100;
  let failSave = new URLSearchParams(location.search).has("failsave");
  const groups: G[] = [
    { id: "root", name: "Family vault", parent: null },
    { id: "bank", name: "Banking", parent: "root" },
    { id: "online", name: "Online", parent: "root" },
    { id: "work", name: "Work", parent: "root" },
    { id: "bin", name: "Recycle Bin", parent: "root" },
  ];
  let entries: E[] = [
    e("e1", "bank", "Sparkasse", "alex.m", "c7!Qw93-longer", "https://banking.example.de", { totp: true, tags: ["finance"] }),
    e("e2", "bank", "PayPal", "family@example.org", "pp-Xk29#vm", "https://www.paypal.com", { totp: true, custom_fields: [{ key: "Security answer", value: "Rosenheim", protected: true }] }),
    e("e3", "bank", "Credit card", "4111 …", "1234", "", { notes: "Call the number on the back if lost.\nLimit raised in March.", custom_fields: [{ key: "PIN", value: "4821", protected: true }, { key: "Customer no.", value: "88-120-554", protected: false }] }),
    e("e4", "online", "GitHub", "oxkey-dev", "gh_p4ss-Zz81!", "https://github.com/login", { totp: true, tags: ["dev", "work"], passkey: { relying_party: "github.com", username: "oxkey-dev", credential_id: "abc", user_handle: "def", public_key: null, private_key: "" } }),
    e("e5", "online", "Netflix", "family@example.org", "nf-Qz00!tv", "https://www.netflix.com"),
    e("e6", "online", "Amazon", "alex@example.org", "am-77Hh#kP", "https://www.amazon.de", { tags: ["shopping"] }),
    e("e7", "online", "Wi-Fi router", "admin", "r0uter-Pa55", "http://192.168.1.1", { attachments: [{ name: "router-backup.cfg", size: 18432 }] }),
    e("e8", "work", "VPN", "m.muster", "vpn-Lm43$wq", "https://vpn.example.com", { totp: true }),
    e("e9", "work", "Jira", "m.muster@example.com", "jr-XX12!mm", "https://example.atlassian.net", { tags: ["work"] }),
    e("e10", "work", "Timesheet", "mmuster", "ts-98Ab#c", "https://time.example.com"),
    e("e11", "bin", "Old forum account", "mustermann", "forum-old", "https://forum.example.net"),
    e("e12", "bin", "Spotify (old)", "family@example.org", "sp-old-11", "https://spotify.com"),
  ];

  const summary = (x: E) => ({ id: x.id, title: x.title, username: x.username, url: x.url, icon, has_totp: x.totp, has_passkey: !!x.passkey, has_ssh_key: false });
  const node = (g: G): GroupNode => ({
    id: g.id, name: g.name, icon,
    children: groups.filter((c) => c.parent === g.id).map(node),
    entries: entries.filter((x) => x.group_id === g.id).map(summary),
  });
  const tree = () => node(groups[0]);
  const err = (kind: string, message: string) => Promise.reject({ kind, message });
  const inBin = (gid: string): boolean => gid === "bin" || (groups.find((g) => g.id === gid)?.parent ? inBin(groups.find((g) => g.id === gid)!.parent!) : false);
  const descendants = (id: string): string[] => [id, ...groups.filter((g) => g.parent === id).flatMap((g) => descendants(g.id))];

  async function edited<T>(value: T) {
    dirty = true;
    // Simulates the background auto-save the Rust side starts after every edit.
    setTimeout(() => {
      if (failSave) void emit("save-failed", { kind: "io", message: "Access to C:\\Users\\you\\Passwords.kdbx was denied. Another program may be using the file." });
      else { dirty = false; void emit("saved", { tree: null }); }
    }, 900);
    return { value, tree: tree(), dirty: true };
  }

  const detailOf = (id: string): E | undefined => entries.find((x) => x.id === id);

  mockIPC((cmd, a) => {
    const args = (a ?? {}) as Record<string, any>;
    if (cmd === "state") return locked ? "locked" : "unlocked";
    if (cmd === "unlock") {
      if (String(args.path).includes("bad")) return err("invalid_file", "not a kdbx file");
      if (String(args.path).includes("busy")) return err("io", "Could not read C:\\busy.kdbx: the file is in use.");
      if (args.password !== "demo") return new Promise((_, rej) => setTimeout(() => rej({ kind: "wrong_credentials", message: "wrong" }), 500));
      locked = false;
      return new Promise((r) => setTimeout(() => r(tree()), 400));
    }
    if (cmd === "fetch_favicon") return "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    if (cmd === "read_qr_file" || cmd === "read_qr_clipboard") return "otpauth://totp/Site:me?secret=JBSWY3DPEHPK3PXP&issuer=Site";
    if (cmd === "get_settings") return mockSettings;
    if (cmd === "set_settings") { mockSettings = args.new; return mockSettings; }
    if (cmd === "last_database") return { database: "C:\\Users\\demo\\Family.kdbx", keyfile: null };
    if (cmd === "create_database") { locked = false; return tree(); }
    if (cmd === "generate_password") return { password: "q7!Lm2-Zx9#vRt4wKp0Y".slice(0, args.length), entropy_bits: 118 };
    if (cmd === "generate_passphrase") return { password: "tidal-lunar-pepper-gentle-cobalt", entropy_bits: 64.6 };
    if (cmd === "browser_integration") return { enabled: mockBrowser, pairings: mockBrowser ? [{ id: "1", browser: "Brave", paired: 1767225600 }] : [] };
    if (cmd === "set_browser_integration") { mockBrowser = (a as { enabled: boolean }).enabled; return null; }
    if (cmd === "remove_pairing") return null;
    if (cmd === "lock_database") { locked = true; return null; }
    if (locked) return err("locked", "no database is open");
    switch (cmd) {
      case "tree": return tree();
      case "recycle_bin_id": return "bin";
      case "search": {
        const q = String(args.query).toLowerCase();
        return entries.filter((x) => !inBin(x.group_id) && [x.title, x.username, x.url, x.notes].some((s) => s.toLowerCase().includes(q))).map(summary);
      }
      case "entry": {
        const x = detailOf(args.id);
        if (!x) return err("not_found", "entry not found");
        const { totp, ...d } = x;
        return { ...d, has_totp: totp };
      }
      case "save":
        if (failSave) return err("io", "Access to C:\\Users\\you\\Passwords.kdbx was denied. Another program may be using the file.");
        dirty = false;
        return { tree: null };
      case "is_dirty": return dirty;
      case "needs_format_upgrade": return false;
      case "entry_history": {
        const x = detailOf(args.id);
        if (!x) return err("not_found", "entry not found");
        const { totp, ...d } = x;
        return [
          { index: 1, modified: 1767225600, entry: { ...d, has_totp: totp, password: "older-pw", url: "http://old.example" } },
          { index: 0, modified: 1764547200, entry: { ...d, has_totp: totp, title: "Old title", password: "oldest" } },
        ];
      }
      case "restore_version": return edited(null);
      case "move_to_group": { const x = detailOf(args.id); if (x) x.group_id = args.groupId; return edited(null); }
      case "save_copy": case "change_credentials": return null;
      case "check_totp": return /^[A-Za-z2-7 =-]+$|^otpauth:\/\//.test(String(args.input).trim()) ? null : err("invalid_operation", "The secret key is not valid Base32.");
      case "save_entry": {
        const d = args.draft as EntryDraft;
        const old = d.id ? detailOf(d.id) : undefined;
        const fields: CustomField[] = d.custom_fields ?? old?.custom_fields ?? [];
        if (old) Object.assign(old, { ...d, custom_fields: fields, tags: d.tags ?? old.tags });
        else entries.push(e(`e${++n}`, args.groupId, d.title, d.username, d.password, d.url, { notes: d.notes, custom_fields: fields, tags: d.tags ?? [] }));
        return edited(old?.id ?? entries[entries.length - 1].id);
      }
      case "delete_entry": {
        const x = detailOf(args.id);
        if (!x) return err("not_found", "entry not found");
        if (inBin(x.group_id)) entries = entries.filter((y) => y !== x); else x.group_id = "bin";
        return edited(null);
      }
      case "restore": {
        const x = detailOf(args.id);
        if (!x) return err("not_found", "entry not found");
        x.group_id = "online";
        return edited("online");
      }
      case "empty_recycle_bin":
        entries = entries.filter((x) => !inBin(x.group_id));
        return edited(null);
      case "create_group": {
        const id = `g${++n}`;
        groups.push({ id, name: args.name, parent: args.parentId });
        return edited(id);
      }
      case "rename_group": {
        const g = groups.find((x) => x.id === args.id);
        if (g) g.name = args.name;
        return edited(null);
      }
      case "delete_group": {
        const g = groups.find((x) => x.id === args.id);
        if (!g) return err("not_found", "group not found");
        if (inBin(g.id)) {
          const ids = descendants(g.id);
          entries = entries.filter((x) => !ids.includes(x.group_id));
          groups.splice(0, groups.length, ...groups.filter((x) => !ids.includes(x.id)));
        } else g.parent = "bin";
        return edited(null);
      }
      case "totp": return detailOf(args.id)?.totp ? { code: "492039", period: 30, remaining: 30 - (Math.floor(Date.now() / 1000) % 30) } : null;
      case "copy_field": return detailOf(args.id) ? null : err("not_found", "entry not found");
    }
    return err("internal", `unmocked command ${cmd}`);
  }, { shouldMockEvents: true });
  (window as unknown as { __oxkeyMock: { failSave: (v: boolean) => void } }).__oxkeyMock = { failSave: (v) => { failSave = v; } };
}
