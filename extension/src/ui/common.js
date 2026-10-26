// List rendering and keyboard navigation for extension pages (dropdown, later the popup).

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

// rows: [{id, title, sub, mono?, plain?, code?, remaining?, period?}]: `mono` sets the sub line in
// monospace, `plain` leaves out the tile. Keeps the selection by id when possible.
export function renderRows(list, rows) {
  const keep = selected(list)?.dataset.id;
  list.replaceChildren(...rows.map((row) => {
    const li = document.createElement('li');
    li.className = 'ox-row';
    li.role = 'option';
    li.dataset.id = row.id;
    const tile = document.createElement('span');
    tile.className = 'tile';
    tile.textContent = initials(row.title || row.sub || '?');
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
  const rowsNow = [...list.children];
  select(list, rowsNow.find((li) => li.dataset.id === keep) ?? rowsNow[0]);
}

export const selected = (list) => list.querySelector('[aria-selected="true"]');

export function select(list, li) {
  for (const row of list.children) row.setAttribute('aria-selected', String(row === li));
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
  const rows = [...list.children];
  if (rows.length) {
    const i = rows.indexOf(selected(list));
    select(list, rows[Math.min(rows.length - 1, Math.max(0, i + step))]);
  }
  event.preventDefault();
  return true;
}
