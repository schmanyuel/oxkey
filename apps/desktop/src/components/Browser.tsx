import { ask, open as pickFile, save as saveFile } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { api, CopyTarget, CsvTable, Edited, EntryDetail, EntrySummary, errorOf, GroupNode, Saved } from "../api";
import { Audit } from "./Audit";
import { Import } from "./Import";
import { allEntries, Draft, isSmart, SMART, findBin, findGroup, groupIds, groupPaths, entryGroups } from "../logic";
import { IconButton } from "./Buttons";
import { Database, saveCopyDialog } from "./Database";
import { Detail, DetailEmpty } from "./Detail";
import { History } from "./History";
import { Editor } from "./Editor";
import { EmptyKind, EntryList } from "./EntryList";
import { Groups } from "./Groups";
import { clearIconCache } from "./EntryIcon";
import { Icon } from "./Icon";
import logo from "../assets/logo.png";
import type { IconChoice } from "./IconPicker";
import { Notice, SaveBanner, SaveState, Shortcuts, StatusBar } from "./StatusBar";

interface Editing { detail: EntryDetail | null; groupId: string }

export function Browser({ initial, autosave, onLocked, onSettings }: { initial: GroupNode; autosave: boolean; onLocked: () => void; onSettings: () => void }) {
  const [tree, setTree] = useState(initial);
  const [binId, setBinId] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [groupId, setGroupId] = useState("all");
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<EntrySummary[] | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [detail, setDetail] = useState<EntryDetail | null>(null);
  const [editing, setEditing] = useState<Editing | null>(null);
  const [groupsOpen, setGroupsOpen] = useState(false);
  const [helpOpen, setHelpOpen] = useState(false);
  const [importing, setImporting] = useState<{ name: string; table: CsvTable } | null>(null);
  const [auditing, setAuditing] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [dbOpen, setDbOpen] = useState(false);
  const [notice, setNotice] = useState<Notice | null>(null);
  const escEditor = useRef<() => void>(() => {});
  const searchRef = useRef<HTMLInputElement>(null);
  const noticeTimer = useRef<number>(0);
  const loadToken = useRef(0);

  const bin = findBin(tree, binId);
  const binSet = useMemo(() => (bin ? groupIds(bin) : new Set<string>()), [tree, binId]);
  const group = groupId === "all" || isSmart(groupId) ? null : findGroup(tree, groupId);

  const groupOf = useMemo(() => entryGroups(tree), [tree]);
  const q = query.trim();
  const items: EntrySummary[] = q
    ? results ?? []
    : groupId === "all" ? allEntries(tree, bin?.id)
    : isSmart(groupId) ? allEntries(tree, bin?.id).filter((e) => SMART[groupId].has(e))
    : !group ? []
    : group.id === bin?.id ? allEntries(group)
    : group.entries;
  const title = q ? "Search results" : groupId === "all" ? "All Entries" : isSmart(groupId) ? SMART[groupId].title : group?.name ?? "";
  const emptyKind: EmptyKind = q ? "search" : groupId === "all" ? "database" : isSmart(groupId) ? "smart" : group?.id === bin?.id ? "bin" : "group";

  function notify(text: string, error = false) {
    setNotice({ text, error });
    clearTimeout(noticeTimer.current);
    noticeTimer.current = window.setTimeout(() => setNotice(null), error ? 6000 : 2500);
  }

  function fail(e: unknown) {
    const err = errorOf(e);
    if (err.kind === "locked") return onLocked();
    notify(err.message, true);
  }

  async function edit<T>(p: Promise<Edited<T>>): Promise<T | undefined> {
    try {
      const r = await p;
      setTree(r.tree);
      setDirty(r.dirty);
      setSaving(r.dirty && autosave);
      setSaveError(null);
      return r.value;
    } catch (e) {
      fail(e);
      return undefined;
    }
  }

  async function select(id: string | null) {
    setSelectedId(id);
    const token = ++loadToken.current;
    if (!id) return setDetail(null);
    try {
      const d = await api.entry(id);
      if (token === loadToken.current) setDetail(d);
    } catch (e) {
      if (token === loadToken.current) { setDetail(null); fail(e); }
    }
  }

  async function copy(field: CopyTarget, label: string): Promise<boolean> {
    if (!selectedId) return false;
    try {
      await api.copyField(selectedId, field);
      notify(`${label} copied`);
      return true;
    } catch (e) {
      fail(e);
      return false;
    }
  }

  async function saveNow() {
    setSaving(true);
    try {
      const r: Saved = await api.save();
      if (r.tree) setTree(r.tree);
      setSaveError(null);
      setDirty(await api.isDirty());
    } catch (e) {
      const err = errorOf(e);
      if (err.kind === "locked") return onLocked();
      setSaveError(err.message);
    }
    setSaving(false);
  }

  async function lock() {
    try {
      await api.lock();
    } catch (e) {
      const err = errorOf(e);
      if (err.kind !== "locked") {
        // The save failed: keep the database open unless the user gives the changes up.
        if (!(await ask(`${err.message}\n\nLock without saving?`, { kind: "warning" }))) return;
        try { await api.lock(true); } catch { /* already locked */ }
      }
    }
    onLocked();
  }

  async function startImport() {
    try {
      const path = await pickFile({ multiple: false, filters: [{ name: "Exports", extensions: ["csv", "json", "xml", "1pux", "txt"] }] });
      if (!path) return;
      setImporting({ name: path.split(/[\\/]/).pop() ?? path, table: await api.readImport(path) });
    } catch (e) { fail(e); }
  }

  async function runImport(table: CsvTable, name: string): Promise<boolean> {
    const r = await edit(api.importCsv(tree.id, name, table));
    if (!r) return false;
    setImporting(null);
    setGroupId(r.group_id);
    notify(`Imported ${r.entries} ${r.entries === 1 ? "entry" : "entries"}`);
    return true;
  }

  function newEntry() {
    const target = group && !binSet.has(group.id) ? group.id : tree.id;
    setEditing({ detail: null, groupId: target });
  }

  function openEditor() {
    if (detail && detail.id === selectedId && !binSet.has(detail.group_id)) setEditing({ detail, groupId: detail.group_id });
  }

  async function saveDraft(d: Draft, { icon, totp }: { icon: IconChoice | null; totp: string | null }): Promise<boolean> {
    if (!editing) return false;
    const id = await edit(api.saveEntry(editing.groupId, { ...d, custom_fields: d.custom_fields, tags: d.tags }, totp));
    if (id === undefined) return false;
    if (icon) {
      await edit("builtin" in icon
        ? api.setEntryIcon(id, { Builtin: { index: icon.builtin } })
        : "png" in icon ? api.setEntryIconPng(id, icon.png)
        : api.setEntryIconImage(id, icon.image));
    }
    // Like the Mac app: an entry with a URL and the default icon gets the site's icon, in the background.
    const current = editing.detail?.icon;
    const isDefault = !icon && (!current || ("Builtin" in current && current.Builtin.index === 0));
    if (isDefault && d.url.trim() && (await api.settings()).download_icons) {
      void api.fetchFavicon(d.url.trim()).then(
        (png) => void edit(api.setEntryIconPng(id, png)), // not re-selecting: the user may have moved on
        () => {}, // offline or no icon: keep the default
      );
    }
    setEditing(null);
    await select(id);
    return true;
  }

  async function saveAttachment(name: string) {
    if (!selectedId) return;
    const path = await saveFile({ defaultPath: name });
    if (!path) return;
    try { await api.saveAttachment(selectedId, name, path); notify(`${name} saved`); } catch (e) { fail(e); }
  }

  async function addAttachment() {
    if (!selectedId) return;
    const path = await pickFile({ multiple: false });
    if (path && (await edit(api.addAttachment(selectedId, path))) !== undefined) await select(selectedId);
  }

  async function removeAttachment(name: string) {
    if (!selectedId || !(await ask(`Remove ${name} from this entry? Older versions of the entry keep it.`, { kind: "warning" }))) return;
    if ((await edit(api.removeAttachment(selectedId, name))) !== undefined) await select(selectedId);
  }

  // Custom icon images are database content: drop them when the vault closes.
  useEffect(() => clearIconCache, []);

  async function moveEntry(groupId: string) {
    if (!selectedId) return;
    if ((await edit(api.moveToGroup(selectedId, groupId))) !== undefined) { notify("Entry moved"); await select(selectedId); }
  }

  async function restoreVersion(index: number) {
    if (!selectedId) return;
    if ((await edit(api.restoreVersion(selectedId, index))) !== undefined) { notify("Version restored"); await select(selectedId); }
  }

  // A KDBX 3 file is only written as KDBX 4 after the user agrees; until then saving is refused.
  useEffect(() => {
    void (async () => {
      try {
        if (!(await api.needsFormatUpgrade())) return;
        const yes = await ask("This database uses the older KDBX 3 format. Upgrade it to KDBX 4 (needed to save changes)? Older versions of KeePass cannot open KDBX 4.", { kind: "warning", okLabel: "Upgrade", cancelLabel: "Not now" });
        if (yes) await edit(api.upgradeFormat());
      } catch { /* locked meanwhile */ }
    })();
  }, []);

  async function removeEntry() {
    if (!selectedId) return;
    const id = selectedId;
    const permanent = detail ? binSet.has(detail.group_id) : false;
    if ((await edit(api.deleteEntry(id))) !== undefined) {
      notify(permanent ? "Entry deleted" : "Moved to the Recycle Bin");
      void select(null);
    }
  }

  async function restore() {
    if (!selectedId) return;
    const gid = await edit(api.restore(selectedId));
    if (gid !== undefined) { notify("Entry restored"); void select(selectedId); }
  }

  // Events from the background auto-save.
  useEffect(() => {
    const subs = [
      listen<Saved>("saved", async (e) => {
        if (e.payload?.tree) setTree(e.payload.tree);
        setSaveError(null);
        const d = await api.isDirty().catch(() => false);
        setDirty(d);
        setSaving(d);
      }),
      // an edit made by the browser extension
      listen<GroupNode>("tree-changed", (e) => setTree(e.payload)),
      listen<{ message: string }>("save-failed", (e) => {
        setSaveError(e.payload.message);
        setSaving(false);
      }),
    ];
    return () => subs.forEach((s) => s.then((un) => un()));
  }, []);

  // Search, 150 ms after the last keystroke; also refreshed when the tree changes.
  useEffect(() => {
    if (!q) return setResults(null);
    let live = true;
    const t = setTimeout(async () => {
      try {
        const r = await api.search(q);
        if (live) setResults(r);
      } catch (e) { if (live) fail(e); }
    }, 150);
    return () => { live = false; clearTimeout(t); };
  }, [q, tree]);

  // The core says which group is the recycle bin; ask again whenever the tree changes.
  useEffect(() => { api.recycleBinId().then(setBinId).catch(() => {}); }, [tree]);

  // A deleted group falls back to All Entries.
  useEffect(() => { if (groupId !== "all" && !isSmart(groupId) && !group) setGroupId("all"); }, [tree]);
  useEffect(() => () => clearTimeout(noticeTimer.current), []);

  // Global keyboard shortcuts; the ref keeps the handler pointed at the latest closures.
  const keys = useRef((_: KeyboardEvent) => {});
  keys.current = (e) => {
    const target = e.target as HTMLElement;
    const typing = target instanceof HTMLElement && target.matches("input, textarea, select");
    const ctrl = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    if (ctrl && k === "f") { e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); }
    else if (ctrl && k === "n") { e.preventDefault(); newEntry(); }
    else if (ctrl && k === "l") { e.preventDefault(); void lock(); }
    else if (ctrl && k === "s" && !e.defaultPrevented) { e.preventDefault(); void saveNow(); }
    else if (ctrl && k === "b" && !editing && selectedId) { e.preventDefault(); void copy("username", "User name"); }
    else if (ctrl && k === "c" && !editing && !typing && selectedId && !window.getSelection()?.toString()) {
      e.preventDefault();
      void copy("password", "Password");
    } else if (e.key === "Escape") {
      if (editing) escEditor.current();
      else if (helpOpen) setHelpOpen(false);
      else if (groupsOpen) setGroupsOpen(false);
      else if (query) setQuery("");
    }
  };
  useEffect(() => {
    const h = (e: KeyboardEvent) => keys.current(e);
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);

  const state: SaveState = saveError ? "failed" : saving ? "saving" : dirty ? "unsaved" : "saved";
  const inBin = !!detail && binSet.has(detail.group_id);

  return (
    <div class="shell">
      <header class="toolbar">
        <span class="brand">
          <img class="brand-mark" src={logo} alt="" width={22} height={22} />
          <span class="brand-name" title={tree.name}>{tree.name || "Oxkey"}</span>
        </span>
        <div class="toolbar-actions">
          <div class="tool-group" role="group" aria-label="Database tools">
            <IconButton icon="save" label="Save now (Ctrl+S)" onClick={() => void saveNow()} />
            <IconButton icon="import" label="Import…" onClick={() => void startImport()} />
            <IconButton icon="shield" label="Audit" onClick={() => setAuditing(true)} />
            <IconButton icon="database" label="Database" onClick={() => setDbOpen(true)} />
            <IconButton icon="gear" label="Settings" onClick={onSettings} />
          </div>
          <IconButton icon="lock" label="Lock database (Ctrl+L)" onClick={() => void lock()} />
          <button class="btn primary" onClick={newEntry}><Icon name="plus" />New Entry</button>
        </div>
      </header>
      {saveError && <SaveBanner message={saveError} busy={saving} onRetry={() => void saveNow()} onCopy={() => void saveCopyDialog(notify)} />}
      <div class="panes">
        <Groups
          tree={tree} binId={binId} selected={groupId} edit={edit} open={groupsOpen}
          onOpenRequest={() => setGroupsOpen(window.matchMedia("(max-width: 899px)").matches)}
          onSelect={(id) => { setGroupId(id); setQuery(""); setGroupsOpen(false); if (selectedId && editing === null) void select(null); }}
        />
        <EntryList
          title={title} items={items} selectedId={selectedId} onSelect={(id) => void select(id)} onOpen={openEditor}
          query={query} onQuery={setQuery} searchRef={searchRef} emptyKind={emptyKind} onNew={newEntry} groupOf={q || groupId === "all" ? groupOf : undefined}
          groupsToggle={
            <button class="btn groups-toggle" aria-expanded={groupsOpen} onClick={() => setGroupsOpen((o) => !o)}>
              <Icon name="list" />Groups
            </button>
          }
          extra={!q && group?.id === bin?.id && bin && items.length > 0 ? <BinBar onEmpty={async () => { if ((await edit(api.emptyRecycleBin())) !== undefined) { notify("Recycle Bin emptied"); void select(null); } }} /> : null}
        />
        <section class="detail-pane" aria-label="Entry details">
          {editing
            ? <Editor key={editing.detail?.id ?? "new"} detail={editing.detail} groups={groupPaths(tree, binId)} groupId={editing.groupId} onGroup={(id) => setEditing({ ...editing, groupId: id })} onSave={saveDraft} escRef={escEditor} onCancel={() => setEditing(null)} />
            : detail && detail.id === selectedId
            ? <Detail
                key={detail.id} d={detail} hasTotp={detail.has_totp} inBin={inBin} copy={copy}
                onEdit={openEditor} onDelete={() => void removeEntry()} onRestore={() => void restore()}
                groups={groupPaths(tree, binId)} onMove={(g) => void moveEntry(g)} onHistory={() => setHistoryOpen(true)}
                onSaveAttachment={(n) => void saveAttachment(n)} onRemoveAttachment={(n) => void removeAttachment(n)} onAddAttachment={() => void addAttachment()}
              />
            : <DetailEmpty />}
        </section>
      </div>
      {importing && <Import fileName={importing.name} initial={importing.table} onImport={runImport} onClose={() => setImporting(null)} />}
      {auditing && (
        <Audit
          entries={allEntries(tree, bin?.id)} onClose={() => setAuditing(false)}
          onShow={(id) => { setGroupId("all"); setQuery(""); void select(id); }}
        />
      )}
      {historyOpen && detail && <History current={detail} onRestore={restoreVersion} onClose={() => setHistoryOpen(false)} />}
      {dbOpen && <Database onCopy={() => saveCopyDialog(notify)} onNotice={(t) => notify(t)} onClose={() => setDbOpen(false)} />}
      {helpOpen && <Shortcuts />}
      <StatusBar state={state} notice={notice} helpOpen={helpOpen} onHelp={() => setHelpOpen((o) => !o)} />
    </div>
  );
}

function BinBar({ onEmpty }: { onEmpty: () => void }) {
  const [asking, setAsking] = useState(false);
  return asking ? (
    <div class="confirm bin-bar" role="group" aria-label="Confirm empty Recycle Bin">
      <span>Delete everything in the Recycle Bin permanently?</span>
      <button class="btn small danger" autoFocus onClick={() => { setAsking(false); onEmpty(); }}>Empty bin</button>
      <button class="btn small" onClick={() => setAsking(false)}>Cancel</button>
    </div>
  ) : (
    <div class="bin-bar"><button class="btn small" onClick={() => setAsking(true)}><Icon name="trash" />Empty Recycle Bin</button></div>
  );
}
