// List rendering and keyboard navigation for extension pages (dropdown, popup), and the save
// choices shared by the card and the popup.

export const api = globalThis.browser ?? globalThis.chrome;

// Applies the selection colour the user picked on the options page.
export async function applyAccent() {
  const theme = new URLSearchParams(globalThis.location?.search).get('theme');
  if (theme === 'dark' || theme === 'light') document.documentElement.dataset.theme = theme;
  try {
    const { accent } = await api.storage.local.get('accent');
    if (accent === 'system') document.documentElement.dataset.accent = 'system';
  } catch { /* default look */ }
}

// One letter: two-letter initials of a title ("GI" for GitHub) told entries apart no better.
const initials = (s) => (s.match(/\p{L}|\p{N}/u)?.[0] ?? '?').toUpperCase();

// Inline icons (static markup, stroked with currentColor).
const ICONS = {
  folder: '<path d="M2.5 4.5a1 1 0 0 1 1-1h2.8l1.4 1.5h4.8a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1z"/>',
  chevron: '<path d="M6.5 4.5 10 8l-3.5 3.5"/>',
  updown: '<path d="M5.5 6 8 3.5 10.5 6M5.5 10 8 12.5 10.5 10"/>',
  check: '<path d="M3.5 8.5l3 3 6-7"/>',
  search: '<circle cx="7" cy="7" r="4"/><path d="m10 10 3 3"/>',
  plus: '<path d="M8 3.5v9M3.5 8h9"/>',
  save: '<path d="M8 3v7M5 7.5 8 10.5l3-3M3.5 12.5h9"/>',
  x: '<path d="m4.5 4.5 7 7m0-7-7 7"/>',
};
export function icon(name) {
  const t = document.createElement('template');
  t.innerHTML = `<svg class="ic" viewBox="0 0 16 16" aria-hidden="true">${ICONS[name]}</svg>`;
  return t.content.firstChild;
}

function ring(remaining, period) {
  const r = 6, c = 2 * Math.PI * r;
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('class', 'ring');
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('aria-hidden', 'true');
  for (const cls of ['bg', 'fg']) {
    const circle = document.createElementNS(ns, 'circle');
    circle.setAttribute('class', cls);
    circle.setAttribute('cx', '8');
    circle.setAttribute('cy', '8');
    circle.setAttribute('r', String(r));
    if (cls === 'fg') {
      circle.setAttribute('stroke-dasharray', String(c));
      circle.setAttribute('stroke-dashoffset', String(c * (1 - remaining / period)));
    }
    svg.append(circle);
  }
  return svg;
}

// rows: [{id, title, sub, icon? (PNG data URI instead of the initials), symbol? (an ICONS name instead of the
// initials), mono?, plain?, code?, remaining?, period?} | {header}]: `mono` sets the sub line in monospace,
// `plain` leaves out the tile, `header` starts a section. Keeps the
// selection by id when possible.
export function renderRows(list, rows) {
  const keep = selected(list)?.dataset.id;
  list.replaceChildren(...rows.map((row) => {
    const li = document.createElement('li');
    if (row.header) {
      li.className = 'ox-sec';
      li.role = 'presentation';
      li.textContent = row.header;
      return li;
    }
    li.className = 'ox-row';
    li.role = 'option';
    li.dataset.id = row.id;
    const tile = document.createElement(row.icon ? 'img' : 'span');
    tile.className = 'tile';
    if (row.icon) { tile.src = row.icon; tile.alt = ''; } else if (row.symbol) { tile.classList.add('sym'); tile.append(icon(row.symbol)); } else tile.textContent = initials(row.title || row.sub || '?');
    const text = document.createElement('span');
    text.className = 'ox-text';
    const title = document.createElement('div');
    title.className = 'ox-title';
    title.textContent = row.title || '(no title)';
    const sub = document.createElement('div');
    sub.className = row.mono ? 'ox-sub mono' : 'ox-sub';
    sub.textContent = row.sub ?? '';
    text.append(title, sub);
    li.append(...(row.plain ? [] : [tile]), text);
    if (row.code) {
      const code = document.createElement('span');
      code.className = 'code';
      code.textContent = row.code;
      code.setAttribute('aria-label', `Code ${row.code}, ${row.remaining} seconds left`);
      li.append(code, ring(row.remaining, row.period));
    }
    return li;
  }));
  const rowsNow = rowsOf(list);
  select(list, rowsNow.find((li) => li.dataset.id === keep) ?? rowsNow[0]);
}

const rowsOf = (list) => [...list.querySelectorAll(':scope > .ox-row')];

// Height of what the page shows. documentElement.scrollHeight can never be smaller than the
// iframe itself, so a card or dropdown that got shorter would stay at its old size.
export const contentHeight = () => Math.ceil(document.body.getBoundingClientRect().height);

export const selected = (list) => list.querySelector('[aria-selected="true"]');

export function select(list, li) {
  for (const row of rowsOf(list)) row.setAttribute('aria-selected', String(row === li));
  if (li) {
    list.setAttribute('aria-activedescendant', li.id ||= `row-${li.dataset.id}`);
    li.scrollIntoView?.({ block: 'nearest' });
  } else {
    list.removeAttribute('aria-activedescendant');
  }
}

// Up/Down move the selection. Returns true when the key was handled.
export function navigate(list, event) {
  const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
  if (!step) return false;
  const rows = rowsOf(list);
  if (rows.length) {
    const i = rows.indexOf(selected(list));
    select(list, rows[Math.min(rows.length - 1, Math.max(0, i + step))]);
  }
  event.preventDefault();
  return true;
}

// --- Group picker ---

// The group tree in tree order: {id, name, path (names below the root, own name last), depth, parent, kids}.
export function groupNodes(group, path = [], parent = null) {
  const node = { id: group.id, name: group.name, path, depth: path.length, parent, kids: group.children.length > 0 };
  return [node, ...group.children.flatMap((child) => groupNodes(child, [...path, child.name], group.id))];
}

// A field that shows the chosen group as a path ("Internet › Development") and opens a filterable
// tree below itself (combobox + listbox). `onResize` runs when it opens or closes (the card's iframe
// follows its content). Keys inside it stay inside it, so Enter/Escape do not save or close the card.
export function groupPicker(host, { label = 'Group', onResize = () => {} } = {}) {
  const uid = host.id || 'group';
  host.classList.add('gp');
  const field = Object.assign(document.createElement('button'), { type: 'button', className: 'gp-field' });
  field.setAttribute('aria-haspopup', 'listbox');
  field.setAttribute('aria-expanded', 'false');
  const text = Object.assign(document.createElement('span'), { className: 'gp-text' });
  const path = Object.assign(document.createElement('span'), { className: 'gp-path' });
  const leaf = Object.assign(document.createElement('b'), { className: 'gp-leaf' });
  text.append(path, leaf);
  field.append(icon('folder'), text, icon('updown'));

  const pop = Object.assign(document.createElement('div'), { className: 'gp-pop', hidden: true });
  const filter = Object.assign(document.createElement('div'), { className: 'gp-filter' });
  const input = Object.assign(document.createElement('input'), { type: 'text', placeholder: 'Filter groups', autocomplete: 'off', spellcheck: false });
  input.setAttribute('role', 'combobox');
  input.setAttribute('aria-autocomplete', 'list');
  input.setAttribute('aria-expanded', 'true');
  input.setAttribute('aria-controls', `${uid}-list`);
  input.setAttribute('aria-label', `Filter ${label.toLowerCase()}`);
  filter.append(icon('search'), input);
  const list = Object.assign(document.createElement('ul'), { className: 'ox-list gp-list', id: `${uid}-list` });
  list.setAttribute('role', 'listbox');
  list.setAttribute('aria-label', label);
  const hints = Object.assign(document.createElement('div'), { className: 'hints' });
  hints.innerHTML = '<span><kbd>↵</kbd> choose</span><span><kbd>←</kbd><kbd>→</kbd> fold</span><span><kbd>esc</kbd> back</span>';
  pop.append(filter, list, hints);
  host.replaceChildren(field, pop);

  let nodes = [];
  let value = null;
  const expanded = new Set();
  const byId = (id) => nodes.find((n) => n.id === id);
  const rowOf = (id) => [...list.children].find((li) => li.dataset.id === id);
  const query = () => input.value.trim().toLowerCase();
  const fullPath = (n) => (n.path.length ? n.path.join(' › ') : n.name);

  function showValue() {
    const n = byId(value);
    path.textContent = n && n.path.length > 1 ? `${n.path.slice(0, -1).join(' › ')} › ` : '';
    leaf.textContent = n ? (n.path.at(-1) ?? n.name) : '';
    field.setAttribute('aria-label', n ? `${label}: ${fullPath(n)}` : label);
  }

  // Empty query: the tree with folded branches left out. Otherwise: every match, flat, with its path.
  function visible() {
    const q = query();
    if (q) return nodes.filter((n) => n.name.toLowerCase().includes(q));
    const shown = new Set();
    return nodes.filter((n) => {
      const ok = !n.parent || (shown.has(n.parent) && expanded.has(n.parent));
      if (ok) shown.add(n.id);
      return ok;
    });
  }

  function render(cursor) {
    const flat = !!query();
    const rows = visible().map((n) => {
      const li = Object.assign(document.createElement('li'), { className: 'ox-row gp-row', id: `${uid}-${n.id}` });
      li.setAttribute('role', 'option');
      li.dataset.id = n.id;
      if (!flat) {
        li.style.setProperty('--depth', n.depth);
        if (n.kids) li.setAttribute('aria-expanded', String(expanded.has(n.id)));
      }
      const dis = Object.assign(document.createElement('span'), { className: 'gp-dis' });
      if (!flat && n.kids) dis.append(icon('chevron'));
      const body = Object.assign(document.createElement('span'), { className: 'ox-text' });
      const title = Object.assign(document.createElement('div'), { className: 'ox-title', textContent: n.name });
      body.append(title);
      if (flat && n.path.length > 1) body.append(Object.assign(document.createElement('div'), { className: 'ox-sub', textContent: n.path.slice(0, -1).join(' › ') }));
      li.append(...(flat ? [] : [dis]), icon('folder'), body);
      if (n.id === value) { li.append(icon('check')); li.classList.add('current'); }
      return li;
    });
    if (!rows.length) {
      const li = Object.assign(document.createElement('li'), { className: 'gp-none', textContent: `No group matches “${input.value.trim()}”` });
      li.setAttribute('role', 'presentation');
      rows.push(li);
    }
    list.replaceChildren(...rows);
    const want = rows.find((li) => li.dataset.id === cursor) ?? rows.find((li) => li.dataset.id === value && !flat) ?? rows.find((li) => li.dataset.id);
    select(list, want);
    sync();
  }

  function sync() {
    const id = list.getAttribute('aria-activedescendant');
    if (id) input.setAttribute('aria-activedescendant', id); else input.removeAttribute('aria-activedescendant');
  }

  function open(initial = '') {
    if (!pop.hidden) return;
    expanded.clear();
    for (let n = byId(value); n; n = byId(n.parent)) expanded.add(n.id);
    if (nodes[0]) expanded.add(nodes[0].id);
    pop.hidden = false;
    field.setAttribute('aria-expanded', 'true');
    input.value = initial;
    render();
    input.focus();
    onResize();
  }

  function close(refocus) {
    if (pop.hidden) return;
    pop.hidden = true;
    field.setAttribute('aria-expanded', 'false');
    input.value = '';
    if (refocus) field.focus();
    onResize();
  }

  function choose(id) {
    if (!byId(id)) return;
    value = id;
    showValue();
    close(true);
  }

  function fold(id, on) {
    if (on) expanded.add(id); else expanded.delete(id);
    render(id);
  }

  field.addEventListener('click', () => (pop.hidden ? open() : close(true)));
  field.addEventListener('keydown', (e) => {
    const typed = e.key.length === 1 && e.key !== ' ' && !e.metaKey && !e.ctrlKey && !e.altKey;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || typed) {
      e.preventDefault();
      e.stopPropagation();
      open(typed ? e.key : '');
    }
  });

  input.addEventListener('input', () => render());
  input.addEventListener('keydown', (e) => {
    const sel = byId(selected(list)?.dataset.id);
    if (navigate(list, e)) { sync(); e.stopPropagation(); return; }
    if (e.key === 'Enter') { if (sel) choose(sel.id); }
    else if (e.key === 'Escape') { if (input.value) { input.value = ''; render(); } else close(true); }
    else if (e.key === 'ArrowRight' && !query() && sel?.kids) {
      if (!expanded.has(sel.id)) fold(sel.id, true);
      else { const child = nodes.find((n) => n.parent === sel.id); if (child) { select(list, rowOf(child.id)); sync(); } }
    } else if (e.key === 'ArrowLeft' && !query() && sel) {
      if (sel.kids && expanded.has(sel.id)) fold(sel.id, false);
      else if (sel.parent) { select(list, rowOf(sel.parent)); sync(); }
    } else return;
    e.preventDefault();
    e.stopPropagation();
  });

  list.addEventListener('mousedown', (e) => e.preventDefault()); // the focus stays in the filter
  list.addEventListener('click', (e) => {
    const li = e.target.closest('.gp-row');
    if (!li) return;
    const n = byId(li.dataset.id);
    if (e.target.closest('.gp-dis') && n.kids) fold(n.id, !expanded.has(n.id));
    else choose(n.id);
  });
  host.addEventListener('focusout', (e) => { if (!host.contains(e.relatedTarget)) close(false); });

  return {
    // Keeps the current group while it still exists, else `preferred`, else the root.
    set(root, preferred) {
      nodes = groupNodes(root);
      value = [value, preferred].find((id) => id && byId(id)) ?? nodes[0]?.id ?? null;
      showValue();
      if (!pop.hidden) render(selected(list)?.dataset.id);
    },
    reset() { value = null; close(false); },
    get value() { return value; },
  };
}

// --- Save choices after a submit (card and popup use the same element ids) ---

const QUESTIONS = {
  new: (site) => [`Save login for ${site}?`, 'Save'],
  changed: () => ['Update password?', 'Update'],
  elsewhere: (site) => [`Add ${site} to an existing entry?`, 'Add URL'],
  replaces_existing: (site) => [`Update the existing entry for ${site}?`, 'Update'],
};

const SAVE_ERRORS = {
  locked: 'Oxkey is locked. Unlock it on your Mac, then press Enter again.',
  offline: 'Oxkey is not running. Start it, then press Enter again.',
  unpaired: 'Oxkey is not paired. Pair it from the Oxkey toolbar button.',
  error: 'Could not save. Press Enter to try again.',
};

const WEAK_NOTE = 'This password contains the site\'s name, which is easy to guess. Consider a generated one.';
const NEW = ''; // value of the "New entry" radio

// The question, the entries a changed password can go to (radios; for `changed` also "New entry",
// which asks for its group right below), the group for a new login, and Save/Later/… .
// `onResize` runs whenever the height changes. `current()` is what Save sends: {action, choice}.
export function saveChoices(onResize = () => {}) {
  const $ = (id) => document.getElementById(id);
  const picker = groupPicker($('group'), { onResize });
  let view = null;

  const checked = () => $('entries').querySelector('input:checked');
  const isNew = () => view.check.kind === 'new' || checked()?.value === NEW;

  function entryRow(id, title, sub, glyph) {
    const row = Object.assign(document.createElement('label'), { className: 'ox-row entry' });
    const radio = Object.assign(document.createElement('input'), { type: 'radio', name: 'entry', value: id, className: 'sr-only' });
    const tile = Object.assign(document.createElement('span'), { className: 'tile' });
    if (glyph) { tile.classList.add('sym'); tile.append(icon(glyph)); } else tile.textContent = initials(title);
    const body = Object.assign(document.createElement('span'), { className: 'ox-text' });
    body.append(Object.assign(document.createElement('div'), { className: 'ox-title', textContent: title }),
      Object.assign(document.createElement('div'), { className: 'ox-sub', textContent: sub }));
    row.append(radio, tile, body);
    return row;
  }

  function update() {
    const { kind } = view.check;
    const fresh = isNew();
    const [question, primary] = (kind === 'changed' || kind === 'elsewhere') && fresh ? [`Save as new entry for ${view.site}?`, 'Save'] : QUESTIONS[kind](view.site);
    $('question').textContent = question;
    $('primary-label').textContent = primary;
    $('group-box').hidden = !fresh;
    $('group-label').textContent = kind === 'new' ? 'Group' : 'Group for the new entry';
  }

  $('entries').addEventListener('change', () => { update(); onResize(); });
  $('more').addEventListener('click', () => {
    const show = $('extra').hidden;
    $('extra').hidden = !show;
    $('more').setAttribute('aria-expanded', String(show));
    onResize();
  });

  return {
    // view: {site, username, check, error, weak}. `fresh` starts over (another login in the popup).
    render(next, fresh = false) {
      view = next;
      const { kind, candidates = [], groups } = view.check;
      if (fresh) {
        picker.reset();
        $('extra').hidden = true;
        $('more').setAttribute('aria-expanded', 'false');
      }
      $('user').textContent = view.username || '(no username)';
      const keep = fresh ? null : checked()?.value;
      // for another site's entry the address says which one it is; all usernames are the same
      const sub = (c) => (kind === 'elsewhere' && c.url?.replace(/^[a-z][a-z0-9+.-]*:\/\//i, '').split('/')[0]) || c.username || '(no username)';
      const rows = candidates.map((c) => entryRow(c.id, c.title || '(no title)', sub(c)));
      if (kind === 'changed' || kind === 'elsewhere') rows.push(entryRow(NEW, 'New entry', 'Keep the old one, save this separately', 'plus'));
      $('entry-list').replaceChildren(...rows);
      const radios = [...$('entry-list').querySelectorAll('input')];
      const pick = radios.find((r) => r.value === keep) ?? radios[0];
      if (pick) pick.checked = true;
      $('entries').hidden = kind === 'new';
      if (groups) picker.set(groups, view.check.last_group);
      $('keep').hidden = kind !== 'replaces_existing';
      const note = SAVE_ERRORS[view.error] ?? (view.weak ? WEAK_NOTE : '');
      $('error').hidden = !note;
      $('error').textContent = note;
      update();
    },
    current() {
      if (isNew()) return { action: view.check.kind === 'new' ? 'save' : 'save_new', choice: picker.value };
      return { action: 'save', choice: checked()?.value };
    },
    // The entry "Open in Oxkey" shows (none for a new login: Oxkey's search for the site).
    entry: () => (isNew() ? undefined : checked()?.value),
  };
}
