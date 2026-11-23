// List rendering and keyboard navigation for extension pages (dropdown, popup), and the save
// choices shared by the card and the popup.

export const api = globalThis.browser ?? globalThis.chrome;

// Applies the selection colour the user picked on the options page.
export async function applyAccent() {
  try {
    const { accent } = await api.storage.local.get('accent');
    if (accent === 'system') document.documentElement.dataset.accent = 'system';
  } catch { /* default look */ }
}

const initials = (s) => (s.match(/\p{L}|\p{N}/gu) ?? ['?']).slice(0, 2).join('').toUpperCase();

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

// rows: [{id, title, sub, icon? (PNG data URI instead of the initials), mono?, plain?, code?, remaining?, period?} | {header}]: `mono` sets the
// sub line in monospace, `plain` leaves out the tile, `header` starts a section. Keeps the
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
    if (row.icon) { tile.src = row.icon; tile.alt = ''; } else tile.textContent = initials(row.title || row.sub || '?');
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

// --- Save choices after a submit (card and popup use the same element ids) ---

const QUESTIONS = {
  new: (site) => [`Save login for ${site}?`, 'Save'],
  changed: () => ['Update password?', 'Update'],
  replaces_existing: (site) => [`Update the existing entry for ${site}?`, 'Update'],
};

const SAVE_ERRORS = {
  locked: 'Oxkey is locked. Unlock it on your Mac, then press Enter again.',
  offline: 'Oxkey is not running. Start it, then press Enter again.',
  unpaired: 'Oxkey is not paired. Pair it from the Oxkey toolbar button.',
  error: 'Could not save. Press Enter to try again.',
};

const WEAK_NOTE = 'This password contains the site\'s name, which is easy to guess. Consider a generated one.';

// Group tree as select options in tree order, each labelled with its full path below the root
// ("Internet › Shopping"), so a nested group is unambiguous and type-ahead finds it by name.
export const groupOptions = (group, path = []) => [
  [group.id, path.length ? path.join(' › ') : group.name],
  ...group.children.flatMap((child) => groupOptions(child, [...path, child.name])),
];

// "Save as new" opens a second step that asks for the group. Per page, reset by `Back` and a new view.
let picking = false;
export const isPicking = () => picking;
export function setPicking(on) { picking = on; }

// view: {site, username, check, error}
export function renderChoices(view) {
  const $ = (id) => document.getElementById(id);
  const { kind, candidates = [], groups } = view.check;
  const step = picking && kind === 'changed'; // second step: the group of the new entry
  const asGroup = kind === 'new' || step;
  const [question, primary] = step ? [`Save as new entry for ${view.site}?`, 'Save'] : QUESTIONS[kind](view.site);
  $('question').textContent = question;
  $('primary-label').textContent = primary;
  $('user').textContent = view.username || '(no username)';
  $('pick-label').textContent = asGroup ? 'Group' : 'Entry';
  const options = asGroup ? groupOptions(groups)
    : candidates.map((c) => [c.id, c.username ? `${c.title} · ${c.username}` : c.title]);
  const keep = $('choice').value;
  $('choice').replaceChildren(...options.map(([id, label]) => new Option(label, id)));
  const want = keep || (asGroup ? view.check.last_group : '');
  if (want && options.some(([id]) => id === want)) $('choice').value = want;
  $('keep').hidden = kind !== 'replaces_existing';
  $('create').hidden = kind !== 'changed' || step;
  $('back').hidden = !step;
  for (const id of ['open-login', 'never', 'later']) $(id).hidden = step;
  const note = SAVE_ERRORS[view.error] ?? (view.weak ? WEAK_NOTE : '');
  $('error').hidden = !note;
  $('error').textContent = note;
}
