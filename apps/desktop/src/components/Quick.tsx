import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "preact/hooks";
import { api, CopyTarget, EntrySummary } from "../api";
import { Icon } from "./Icon";

/** The floating search window behind the global shortcut: Enter copies the password, Ctrl+B the user name. */
export function Quick() {
  const [query, setQuery] = useState("");
  const [items, setItems] = useState<EntrySummary[]>([]);
  const [sel, setSel] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  function reset() {
    setQuery("");
    setItems([]);
    setSel(0);
  }
  useEffect(() => {
    const subs = [
      listen("quick-opened", () => { reset(); input.current?.focus(); }),
      listen("quick-closed", reset), // drops the entries held in this hidden window
      listen("locked", reset),
    ];
    return () => subs.forEach((s) => void s.then((f) => f()));
  }, []);
  useEffect(() => {
    let current = true;
    if (query.trim() === "") { setItems([]); return; }
    api.search(query.trim()).then((r) => { if (current) { setItems(r.slice(0, 50)); setSel(0); } }).catch(() => {});
    return () => { current = false; };
  }, [query]);

  async function copy(field: CopyTarget) {
    const e = items[sel];
    if (!e) return;
    try { await api.copyField(e.id, field); } catch { return; }
    void invoke("hide_quick");
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") void invoke("hide_quick");
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      setSel((s) => Math.max(0, Math.min(items.length - 1, s + (e.key === "ArrowDown" ? 1 : -1))));
    } else if (e.key === "Enter") { e.preventDefault(); void copy("password"); }
    else if (e.ctrlKey && e.key.toLowerCase() === "b") { e.preventDefault(); void copy("username"); }
  }

  return (
    <main class="quick" onKeyDown={onKey}>
      <div class="search-box">
        <Icon name="search" />
        <input
          ref={input} class="input" aria-label="Search Oxkey" placeholder="Search Oxkey" autoFocus autoComplete="off"
          spellcheck={false} value={query} onInput={(e) => setQuery(e.currentTarget.value)}
        />
      </div>
      <ul class="entries" role="listbox" aria-label="Results">
        {items.map((e, i) => (
          <li key={e.id} role="option" aria-selected={i === sel} class={`entry${i === sel ? " selected" : ""}`}
            onMouseMove={() => setSel(i)} onClick={() => { setSel(i); void copy("password"); }}>
            <span class="tile" aria-hidden="true">{(e.title.trim()[0] ?? "?").toUpperCase()}</span>
            <span class="entry-text">
              <span class="entry-title">{e.title || "(untitled)"}</span>
              <span class="entry-sub muted">{e.username || e.url || " "}</span>
            </span>
          </li>
        ))}
      </ul>
      <footer class="muted"><kbd>Enter</kbd> password · <kbd>Ctrl+B</kbd> user name · <kbd>Esc</kbd> close</footer>
    </main>
  );
}
