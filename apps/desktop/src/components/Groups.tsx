import { useEffect, useRef, useState } from "preact/hooks";
import { api, Edited, EntryIcon as Ic, GroupNode } from "../api";
import { allEntries, findBin, SMART, findGroup, groupColorIndex, groupIds, groupSymbol } from "../logic";
import { IconButton } from "./Buttons";
import { EntryIcon } from "./EntryIcon";
import { Icon } from "./Icon";
import { IconPicker } from "./IconPicker";

// Preact ignores autoFocus; WebView2 keeps focus on the clicked button, so focus explicitly.
const focusOnMount = (el: HTMLInputElement | null) => el?.focus();

type Mode ={ kind: "new" | "rename" | "delete" } | null;
export type Edit = <T>(p: Promise<Edited<T>>) => Promise<T | undefined>;

interface Row { id: string; name: string; level: number; kind: "all" | "smart" | "group" | "bin" | "header"; count?: number; icon?: Ic }

/** KeePass default folder icons (0 key, 48 and 49 folder) fall back to the name-based glyph. */
const chosen = (i?: Ic) => i && !("Builtin" in i && [0, 48, 49].includes(i.Builtin.index));

function rows(root: GroupNode, bin: GroupNode | null): Row[] {
  const live = allEntries(root, bin?.id);
  const out: Row[] = [
    { id: "all", name: "All Entries", level: 1, kind: "all", count: live.length },
    ...(Object.entries(SMART) as [keyof typeof SMART, (typeof SMART)[keyof typeof SMART]][])
      .map(([id, m]): Row => ({ id, name: m.title, level: 1, kind: "smart", count: live.filter((e) => m.has(e)).length }))
      .filter((r) => r.count),
    // like the Mac sidebar, the root is not a row: its name heads its children
    { id: root.id, name: root.name, level: 1, kind: "header" },
  ];
  const walk = (g: GroupNode, level: number) => {
    out.push({ id: g.id, name: g.name, level, kind: "group", icon: g.icon });
    g.children.filter((c) => c !== bin).forEach((c) => walk(c, level + 1));
  };
  root.children.filter((c) => c !== bin).forEach((c) => walk(c, 1));
  if (bin) {
    out.push({ id: bin.id, name: "Recycle Bin", level: 1, kind: "bin", count: allEntries(bin).length });
    bin.children.forEach((c) => walk(c, 2));
  }
  return out;
}

export function Groups(p: {
  tree: GroupNode; binId: string | null; selected: string; onSelect: (id: string) => void; edit: Edit;
  open: boolean; onOpenRequest: () => void;
}) {
  const [mode, setMode] = useState<Mode>(null);
  const [text, setText] = useState("");
  const [picking, setPicking] = useState(false);
  const treeRef = useRef<HTMLUListElement>(null);
  const bin = findBin(p.tree, p.binId);
  const all = rows(p.tree, bin);
  const list = all.filter((r) => r.kind !== "header");
  const binSet = bin ? groupIds(bin) : new Set<string>();
  const group = findGroup(p.tree, p.selected);
  const real = group && group.id !== p.tree.id && !binSet.has(group.id) ? group : null;
  const inBin = !!group && binSet.has(group.id) && group.id !== bin?.id;
  const canRename = !!group && group.id !== bin?.id;
  const canDelete = !!real || inBin;

  const startRename = () => {
    if (!canRename || !group) return;
    p.onOpenRequest();
    setText(group.name);
    setMode({ kind: "rename" });
  };
  // F2 renames the selected group from anywhere in the browser.
  const f2 = useRef(startRename);
  f2.current = startRename;
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (e.key === "F2") { e.preventDefault(); f2.current(); }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);
  useEffect(() => setMode(null), [p.selected]);

  async function commit() {
    const name = text.trim();
    const m = mode?.kind;
    if (!name || (!group && m !== "new")) return setMode(null);
    if (m === "new") {
      // No real group selected (All Entries, Passkeys, ...): create at the top level.
      const parent = group && (real || group.id === p.tree.id) ? group.id : p.tree.id;
      const id = await p.edit(api.createGroup(parent, name));
      if (id) p.onSelect(id);
    } else if (m === "rename" && group && name !== group.name) {
      await p.edit(api.renameGroup(group.id, name));
    }
    setMode(null);
    treeRef.current?.querySelector<HTMLElement>('[tabindex="0"]')?.focus();
  }

  async function remove() {
    if (!group) return;
    const id = group.id;
    const ok = await p.edit(api.deleteGroup(id));
    if (ok !== undefined) p.onSelect("all");
    setMode(null);
  }

  function onKey(e: KeyboardEvent) {
    const i = list.findIndex((r) => r.id === p.selected);
    const n = e.key === "ArrowDown" ? i + 1 : e.key === "ArrowUp" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? list.length - 1 : -2;
    if (n === -2 || (e.target as HTMLElement).tagName === "INPUT") return;
    e.preventDefault();
    const next = list[Math.max(0, Math.min(list.length - 1, n))];
    p.onSelect(next.id);
    requestAnimationFrame(() => treeRef.current?.querySelector<HTMLElement>(`[data-id="${next.id}"]`)?.focus());
  }

  const entryCount = group ? allEntries(group).length : 0;
  const nameInput = (label: string) => (
    <input
      class="input" aria-label={label} value={text} ref={focusOnMount} spellcheck={false}
      onInput={(e) => setText(e.currentTarget.value)}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") { e.preventDefault(); void commit(); }
        if (e.key === "Escape") setMode(null);
      }}
      onBlur={() => setMode(null)}
    />
  );

  return (
    <nav class={`groups${p.open ? " open" : ""}`} aria-label="Groups">
      <div class="pane-head">
        <h2 class="pane-title">Groups</h2>
        <IconButton small icon="folderPlus" label="New Group" title="New Group" onClick={() => { setText(""); setMode({ kind: "new" }); }} />
        <IconButton small icon="edit" label="Rename Group (F2)" title="Rename Group (F2)" disabled={!canRename} onClick={startRename} />
        <IconButton small icon="star" label="Group Icon" title="Group Icon" disabled={!canRename} pressed={picking} onClick={() => setPicking((x) => !x)} />
        <IconButton small icon="trash" label="Delete Group" title="Delete Group" disabled={!canDelete} onClick={() => setMode({ kind: "delete" })} />
      </div>
      {mode?.kind === "new" && <div class="pane-note">{nameInput("Name")}</div>}
      {mode?.kind === "delete" && group && (
        <div class="pane-note">
          <div class="confirm" role="group" aria-label="Confirm delete">
            <span>{inBin ? `Delete group “${group.name}”? This also deletes ${entryCount} ${entryCount === 1 ? "entry" : "entries"} in it and its subgroups. This cannot be undone.` : `Move group “${group.name}” and its ${entryCount} ${entryCount === 1 ? "entry" : "entries"} to the Recycle Bin?`}</span>
            <button class="btn small danger" onClick={remove} autoFocus>{inBin ? "Delete Permanently" : "Move to Recycle Bin"}</button>
            <button class="btn small" onClick={() => setMode(null)}>Cancel</button>
          </div>
        </div>
      )}
      {picking && group && (
        <IconPicker
          current={"Builtin" in group.icon ? group.icon.Builtin.index : null} allowImage={false}
          onClose={() => setPicking(false)}
          onPick={(c) => { if ("builtin" in c) { setPicking(false); void p.edit(api.setGroupIcon(group.id, { Builtin: { index: c.builtin } })); } }}
        />
      )}
      <ul class="tree" role="tree" aria-label="Groups" ref={treeRef} onKeyDown={onKey}>
        {all.map((r) => {
          if (r.kind === "header") return <li key="hdr" role="presentation" class="section">{r.name}</li>;
          const sel = r.id === p.selected;
          return (
            <li
              key={r.id} role="treeitem" aria-level={r.level} aria-selected={sel}
              tabIndex={sel ? 0 : -1} data-id={r.id}
              class={`row lvl-${Math.min(r.level, 6)}${sel ? " selected" : ""}`}
              onClick={() => p.onSelect(r.id)}
            >
              {r.kind === "group" && r.icon && chosen(r.icon)
                ? <EntryIcon icon={r.icon} title={r.name} size="small" />
                : r.kind === "group"
                ? <span class={`gicon g-${groupColorIndex(r.name)}`}><Icon name={groupSymbol(r.name)} /></span>
                : <span class={`gicon${r.kind === "bin" ? "" : " accent"}`}><Icon name={r.kind === "all" ? "stack" : r.kind === "smart" ? SMART[r.id as keyof typeof SMART].icon : "bin"} /></span>}
              {sel && mode?.kind === "rename" ? nameInput("Group name") : <span class="name">{r.name}</span>}
              {r.count !== undefined && <span class="count muted" aria-label={`${r.count} entries`}>{r.count}</span>}
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
