// The Quick Search demo in the hero. Shared by the build (first render) and the browser (live search).
// Sample data only: nothing is copied and nothing leaves the page.

const esc = (s) =>
  String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

/** Entries whose name, user or group contain every word of the query; names that start with it first. */
export function filter(entries, query) {
  const q = query.trim().toLowerCase();
  if (!q) return entries.map((e, i) => i);
  const words = q.split(/\s+/);
  const hits = [];
  entries.forEach(([name, user, group], i) => {
    const hay = `${name} ${user} ${group}`.toLowerCase();
    if (!words.every((w) => hay.includes(w))) return;
    const n = name.toLowerCase();
    hits.push([n.startsWith(q) ? 0 : n.includes(q) ? 1 : 2, i]);
  });
  return hits.sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(([, i]) => i);
}

const STEAM = "23456789BCDFGHJKMNPQRTVWXY";
/** A made-up code that changes every 30 seconds, like a real one-time code (not a real TOTP). */
export function code(name, kind, now = Date.now()) {
  let h = 2166136261 ^ Math.floor(now / 30000);
  for (const c of name) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  h >>>= 0;
  if (kind === "steam") {
    let s = "";
    for (let i = 0; i < 5; i++, h = Math.floor(h / 26) + i * 7919) s += STEAM[h % 26];
    return s;
  }
  const d = String(h % 1000000).padStart(6, "0");
  return `${d.slice(0, 3)} ${d.slice(3)}`;
}

export function row(entry, index, active, t, now) {
  const [name, user, group, kind] = entry;
  const otp = kind
    ? `<span class="qs-otp"><svg class="qs-ring" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6.5"/></svg>${esc(code(name, kind, now))}</span>`
    : "";
  return `<li role="option" id="qs-opt-${index}" data-index="${index}" aria-selected="${active}"${active ? ' class="is-active"' : ""}>
            <span class="qs-avatar" aria-hidden="true">${esc(name[0])}</span>
            <span class="qs-text"><span class="qs-name">${esc(name)}</span><span class="qs-sub">${esc(user)} · ${esc(group)}</span></span>
            ${otp}<span class="qs-hint" aria-hidden="true">${esc(t.copy)}</span>
          </li>`;
}

/** Wires up the demo on the page. */
export function init(root) {
  const t = JSON.parse(root.querySelector("[data-qs-data]").textContent);
  const input = root.querySelector("[data-qs-input]");
  const list = root.querySelector("[data-qs-list]");
  const empty = root.querySelector("[data-qs-empty]");
  const status = root.querySelector("[data-qs-status]");
  let hits = [];
  let active = 0;
  let flash = 0;

  const render = () => {
    hits = filter(t.entries, input.value);
    active = Math.min(active, Math.max(0, hits.length - 1));
    const now = Date.now();
    list.innerHTML = hits.map((i, k) => row(t.entries[i], i, k === active, t, now)).join("");
    list.hidden = hits.length === 0;
    empty.hidden = hits.length > 0;
    empty.textContent = t.empty.replace("{q}", input.value.trim());
    input.setAttribute("aria-activedescendant", hits.length ? `qs-opt-${hits[active]}` : "");
    status.textContent = hits.length ? t.results.replace("{n}", hits.length) : empty.textContent;
  };

  const select = (k) => {
    if (!hits.length) return;
    active = (k + hits.length) % hits.length;
    for (const li of list.children) {
      const on = li.dataset.index === String(hits[active]);
      li.classList.toggle("is-active", on);
      li.setAttribute("aria-selected", String(on));
      if (on) li.scrollIntoView({ block: "nearest" });
    }
    input.setAttribute("aria-activedescendant", `qs-opt-${hits[active]}`);
  };

  const copy = () => {
    const li = list.querySelector(".is-active");
    if (!li) return;
    const hint = li.querySelector(".qs-hint");
    hint.textContent = t.copied;
    li.classList.add("is-copied");
    status.textContent = t.copiedStatus.replace("{name}", t.entries[hits[active]][0]);
    clearTimeout(flash);
    flash = setTimeout(() => {
      hint.textContent = t.copy;
      li.classList.remove("is-copied");
    }, 1600);
  };

  input.addEventListener("input", () => {
    active = 0;
    render();
  });
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      select(active + (e.key === "ArrowDown" ? 1 : -1));
    } else if (e.key === "Enter") {
      e.preventDefault();
      copy();
    } else if (e.key === "Escape" && input.value) {
      input.value = "";
      active = 0;
      render();
    }
  });
  list.addEventListener("pointermove", (e) => {
    const li = e.target.closest("li");
    if (li) select(hits.indexOf(Number(li.dataset.index)));
  });
  list.addEventListener("click", (e) => {
    const li = e.target.closest("li");
    if (!li) return;
    select(hits.indexOf(Number(li.dataset.index)));
    copy();
    input.focus({ preventScroll: true });
  });

  // ⇧⌘Space (⇧Ctrl+Space elsewhere) jumps into the search, like Quick Search in the app.
  document.addEventListener("keydown", (e) => {
    if (e.code === "Space" && e.shiftKey && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      input.scrollIntoView({ block: "center", behavior: "smooth" });
      input.focus({ preventScroll: true });
      input.select();
    }
  });

  // Codes change every 30 seconds; the ring shows the time left.
  const tick = () => {
    const elapsed = (Date.now() % 30000) / 30000;
    root.style.setProperty("--otp-elapsed", elapsed.toFixed(3));
    if (elapsed < 0.04) render();
  };
  render();
  tick();
  setInterval(tick, 1000);
}

if (typeof document !== "undefined") {
  const root = document.querySelector("[data-qs]");
  if (root) init(root);
}
