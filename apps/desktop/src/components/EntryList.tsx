import { ComponentChildren, Ref } from "preact";
import { useEffect } from "preact/hooks";
import { EntrySummary } from "../api";
import { EntryIcon } from "./EntryIcon";
import { groupColorIndex, groupSymbol } from "../logic";
import { Icon } from "./Icon";

export type EmptyKind = "search" | "database" | "group" | "bin" | "smart";

function Empty({ kind, query, onNew }: { kind: EmptyKind; query: string; onNew: () => void }) {
  const text = {
    search: [`No Results for “${query}”`, "Check the spelling or try a new search."],
    database: ["This Group Is Empty", "This database has no entries yet. Everything you change is saved to the file automatically."],
    group: ["This Group Is Empty", "Add an entry here, or pick another group on the left."],
    smart: ["Nothing Here Yet", "Passkeys and SSH keys saved in this database appear here automatically."],
    bin: ["The Recycle Bin Is Empty", "Deleted entries and groups wait here until you restore them or empty the bin."],
  }[kind];
  return (
    <div class="empty">
      <h3>{text[0]}</h3>
      <p class="muted">{text[1]}</p>
      {(kind === "database" || kind === "group") && (
        <button class="btn primary" onClick={onNew}>New Entry <kbd>Ctrl+N</kbd></button>
      )}
    </div>
  );
}

export function EntryList(p: {
  title: string; items: EntrySummary[]; selectedId: string | null; onSelect: (id: string) => void;
  onOpen: () => void; query: string; onQuery: (q: string) => void; searchRef: Ref<HTMLInputElement>;
  groupsToggle: ComponentChildren; emptyKind: EmptyKind; onNew: () => void; extra?: ComponentChildren;
  /** When set, each row shows the group its entry is in. */
  groupOf?: Map<string, { id: string; name: string }>;
}) {
  const i = p.items.findIndex((e) => e.id === p.selectedId);
  useEffect(() => {
    if (p.selectedId) document.getElementById(`opt-${p.selectedId}`)?.scrollIntoView({ block: "nearest" });
  }, [p.selectedId]);

  function onKey(e: KeyboardEvent) {
    const n = e.key === "ArrowDown" ? i + 1 : e.key === "ArrowUp" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? p.items.length - 1 : null;
    if (n !== null && p.items.length) {
      e.preventDefault();
      p.onSelect(p.items[Math.max(0, Math.min(p.items.length - 1, n))].id);
    } else if (e.key === "Enter" && i >= 0) {
      e.preventDefault();
      p.onOpen();
    }
  }

  return (
    <section class="list-pane" aria-label="Entries">
      <div class="search">
        {p.groupsToggle}
        <div class="search-box">
          <Icon name="search" />
          <input
            ref={p.searchRef} class="input" type="search" aria-label="Search entries" placeholder="Search" title="Search (Ctrl+F)"
            value={p.query} autoComplete="off" spellcheck={false}
            onInput={(e) => p.onQuery(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown" && p.items.length) { e.preventDefault(); document.getElementById("entry-list")?.focus(); if (i < 0) p.onSelect(p.items[0].id); }
            }}
          />
        </div>
      </div>
      <div class="list-head">
        <h2 class="pane-title">{p.title}</h2>
        <span class="muted" aria-live="polite">{p.items.length} {p.items.length === 1 ? "entry" : "entries"}</span>
      </div>
      {p.extra}
      {p.items.length === 0 ? (
        <Empty kind={p.emptyKind} query={p.query.trim()} onNew={p.onNew} />
      ) : (
        <ul
          id="entry-list" class="entries" role="listbox" tabIndex={0} aria-label="Entries"
          aria-activedescendant={i >= 0 ? `opt-${p.selectedId}` : undefined} onKeyDown={onKey}
        >
          {p.items.map((e) => {
            const g = p.groupOf?.get(e.id);
            return (
            <li
              key={e.id} id={`opt-${e.id}`} role="option" aria-selected={e.id === p.selectedId}
              class={`entry${e.id === p.selectedId ? " selected" : ""}`}
              onClick={() => { p.onSelect(e.id); document.getElementById("entry-list")?.focus(); }}
              onDblClick={p.onOpen}
            >
              <EntryIcon icon={e.icon} title={e.title} />
              <span class="entry-text">
                <span class="entry-title">{e.title || "(untitled)"}</span>
                <span class="entry-sub muted">{e.username || e.url || " "}</span>
              </span>
              {g && (
                <span class="group-chip" title={`Group: ${g.name}`}>
                  <span class={`gicon g-${groupColorIndex(g.name)}`}><Icon name={groupSymbol(g.name)} /></span>
                  <span class="group-chip-name">{g.name}</span>
                </span>
              )}
              {e.has_totp && <span class="totp muted" title="Has a one-time code"><Icon name="clock" /><span class="sr-only">Has a one-time code</span></span>}
            </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
