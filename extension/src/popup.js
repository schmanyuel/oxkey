// Toolbar popup: entries for the tab, recent ones and pending logins; search, fill, copy and a new
// entry. The background does every request over the `popup` port and fills only the active tab.
import { api, applyAccent, groupPicker, icon, navigate, renderRows, saveChoices, select, selected } from './ui/common.js';

const $ = (id) => document.getElementById(id);
const ask = (type) => api.runtime.sendMessage({ to: 'oxkey', type });
const list = $('list');
const port = api.runtime.connect({ name: 'popup' });

let entries = { state: 'loading', site: null, sections: [] }; // answer for the current query
let pending = []; // [{id, site, username}]
let items = new Map(); // row id -> entry or pending login
let confirming = null; // entry id waiting for "fill anyway?"
let choosing = null; // pending login id whose choices were asked for
let pane = 'main'; // 'main' | 'form' | 'choices'
const choices = saveChoices();
const formGroup = groupPicker($('f-group'));

const STATUS = {
  locked: 'Oxkey is locked',
  offline: 'Oxkey is not running',
  unpaired: 'Not paired',
};

const STATES = {
  loading: ['Connecting to Oxkey…', ''],
  locked: ['Oxkey is locked', 'Unlock it on your Mac to continue.'],
  offline: ['Oxkey is not running', 'Start Oxkey on your Mac.'],
  unpaired: ['Oxkey is not paired', 'Pair it below.'],
  error: ['Something went wrong', 'Close the popup and try again.'],
};
const FAILED = new Set(['locked', 'offline', 'unpaired', 'error']);

const NOTES = {
  copied: 'Copied',
  saved: 'Saved',
  stored: 'Already in Oxkey',
  nofill: 'No login form to fill on this page',
  nopage: 'Open a web page first',
  unreachable: 'The page does not answer. Reload it, then try again.',
  nototp: 'This entry has no one-time code',
  gone: 'This entry no longer exists',
  badurl: 'Enter a web address as URL',
  locked: 'Oxkey is locked. Unlock it on your Mac.',
  offline: 'Oxkey is not running',
  unpaired: 'Oxkey is not paired',
  error: 'Something went wrong',
};

const COPY = { b: 'username', c: 'password', t: 'totp' };

let noteTimer;
function note(key) {
  $('note').textContent = NOTES[key] ?? NOTES.error;
  clearTimeout(noteTimer);
  noteTimer = setTimeout(() => { $('note').textContent = ''; }, 2500);
}

function showStatus(state, database) {
  $('status').dataset.state = state;
  $('status').textContent = state === 'unlocked' ? `Oxkey (Mac) · ${database}`
    : state === 'locked' && database ? `Oxkey (Mac) · ${database} · locked`
    : STATUS[state] ?? state;
}

const query = () => $('q').value.trim();
const load = () => port.postMessage({ type: 'list', query: query() });

function show(name) {
  pane = name;
  $('main').hidden = name !== 'main';
  $('form').hidden = name !== 'form';
  $('choices').hidden = name !== 'choices';
  if (name === 'main') $('q').focus();
}

function closeConfirm() {
  confirming = null;
  $('confirm').hidden = true;
}

function render() {
  const sections = [...entries.sections, ...(query() ? [] : [['Pending logins', pending]])];
  const rows = [];
  items = new Map();
  for (const [header, found] of sections) {
    if (!found.length) continue;
    if (header) rows.push({ header });
    for (const item of found) {
      items.set(item.id, item);
      rows.push(item.pending
        ? { id: item.id, title: item.site, symbol: 'save', sub: `Not saved yet · ${item.username || 'no username'}` }
        : { id: item.id, title: item.title, icon: item.icon, sub: item.username });
    }
  }
  renderRows(list, rows);
  for (const li of list.querySelectorAll('.ox-row')) if (items.get(li.dataset.id).pending) li.append(forgetButton(li.dataset.id));
  list.hidden = !rows.length;
  let message = STATES[entries.state];
  if (entries.state === 'ready' && !rows.length) {
    message = query() ? [`Nothing found for “${query()}”`, '']
      : [entries.site ? `No logins for ${entries.site}` : 'No logins for this page', 'Type to search all entries.'];
  }
  $('state').hidden = !message;
  if (message) {
    $('state').querySelector('b').textContent = message[0];
    $('state').querySelector('span').textContent = message[1];
  }
}

// The ✕ on a pending login: throw it away without saving.
const forget = (id) => port.postMessage({ type: 'forget', id });
function forgetButton(id) {
  const button = Object.assign(document.createElement('button'), { type: 'button', className: 'forget', title: 'Discard (⌘⌫)' });
  button.setAttribute('aria-label', `Discard pending login for ${items.get(id).site}`);
  button.append(icon('x'));
  button.addEventListener('click', () => forget(id));
  return button;
}

// Where an entry belongs, for "fill anyway?".
function siteOf(entry) {
  if (!entry?.url) return entry?.title || 'no site';
  try { return new URL(entry.url).host || entry.url; } catch { return entry.url; }
}

function fill(id, confirmed = false) {
  closeConfirm();
  port.postMessage({ type: 'fill', entry_id: id, ...(confirmed ? { confirmed: true } : {}) });
}

function activate(item) {
  if (!item) return;
  if (item.pending) {
    choosing = item.id;
    port.postMessage({ type: 'pending', id: item.id });
  } else {
    fill(item.id);
  }
}

const formValues = () => ({
  type: 'save',
  title: $('f-title').value.trim(),
  url: $('f-url').value.trim(),
  username: $('f-username').value,
  password: $('f-password').value,
  group_id: formGroup.value,
});

function act(action) {
  const pick = choices.current();
  port.postMessage({ type: 'act', id: choosing, action: action === 'save' ? pick.action : action, choice: pick.choice });
}

port.onMessage.addListener((m) => {
  if (m.type === 'entries') {
    if (m.query !== query()) return; // an older search
    entries = m;
    render();
  } else if (m.type === 'pending') {
    pending = m.logins.map((l) => ({ ...l, pending: true }));
    render();
  } else if (m.type === 'status') {
    showStatus(m.state, m.database);
    if (m.state !== 'unlocked') {
      // Locked or gone: nothing from the vault stays on screen.
      entries = { state: m.state === 'locked' ? 'locked' : 'offline', site: entries.site, sections: [] };
      closeConfirm();
      show('main');
      render();
    } else if (FAILED.has(entries.state)) {
      load();
      if (choosing) port.postMessage({ type: 'pending', id: choosing });
    }
  } else if (m.type === 'confirm') {
    confirming = m.entry_id;
    $('confirm-text').textContent = `Belongs to ${siteOf(items.get(m.entry_id))}, fill on ${m.site} anyway?`;
    $('confirm').hidden = false;
  } else if (m.type === 'filled') {
    window.close();
  } else if (m.type === 'note') {
    if (m.note !== 'locked') choosing = null; // after an unlock the choices come by themselves
    note(m.note);
    if (m.note === 'gone') load();
  } else if (m.type === 'form') {
    $('f-title').value = m.title;
    $('f-url').value = m.url;
    $('f-username').value = '';
    $('f-password').value = m.password;
    formGroup.reset();
    formGroup.set(m.groups, m.last_group);
    show('form');
    $('f-username').focus();
  } else if (m.type === 'password') {
    $('f-password').value = m.password;
  } else if (m.type === 'saved') {
    show('main');
    note('saved');
    load();
  } else if (m.type === 'choices') {
    if (m.id !== choosing) return;
    const first = pane !== 'choices';
    $('choices-site').textContent = m.site;
    choices.render(m, first);
    show('choices');
    if (first) $('primary').focus();
  } else if (m.type === 'decided') {
    choosing = null;
    show('main');
    if (m.action === 'save') note('saved');
  }
});

// The selected entry in Oxkey; without one, Oxkey's search for the query.
function openInOxkey() {
  const item = items.get(selected(list)?.dataset.id);
  port.postMessage(item && !item.pending ? { type: 'open', entry_id: item.id } : { type: 'open', query: $('q').value });
  window.close();
}

function mainKey(e) {
  if (confirming) {
    if (e.key === 'Enter') { e.preventDefault(); fill(confirming, true); return; }
    if (e.key === 'Escape') { e.preventDefault(); closeConfirm(); return; }
    closeConfirm();
  }
  // Enter on a focused ✕ presses it, not the selected row.
  if (e.key === 'Enter' && e.target.className === 'forget') return;
  if (navigate(list, e)) return;
  const item = items.get(selected(list)?.dataset.id);
  const key = e.key.toLowerCase();
  if (e.metaKey && e.key === 'Backspace' && item?.pending) {
    e.preventDefault();
    forget(item.id);
  } else if (e.key === 'Enter') {
    e.preventDefault();
    activate(item);
  } else if (e.metaKey && key === 'n') {
    e.preventDefault();
    port.postMessage({ type: 'form' });
  } else if (e.metaKey && key === 'e') {
    e.preventDefault();
    openInOxkey();
  } else if (e.metaKey && COPY[key] && item && !item.pending) {
    // Cmd+C on selected search text copies that text.
    if (key === 'c' && $('q').selectionStart !== $('q').selectionEnd) return;
    e.preventDefault();
    port.postMessage({ type: 'copy', entry_id: item.id, field: COPY[key] });
  } else if (e.key === 'Escape') {
    e.preventDefault();
    if ($('q').value) { $('q').value = ''; load(); } else window.close();
  }
}

function formKey(e) {
  if (e.metaKey && e.key.toLowerCase() === 'r') { e.preventDefault(); port.postMessage({ type: 'generate' }); }
  else if (e.metaKey && e.key === 'Enter') { e.preventDefault(); port.postMessage(formValues()); }
  else if (e.key === 'Escape') { e.preventDefault(); show('main'); }
}

function choicesKey(e) {
  if (e.key === 'Escape') { e.preventDefault(); choosing = null; show('main'); }
  // On a button Enter clicks that button; everywhere else it saves.
  if (e.key === 'Enter' && e.target.tagName !== 'BUTTON') { e.preventDefault(); act('save'); }
}

document.addEventListener('keydown', (e) => {
  if (pane === 'form') formKey(e);
  else if (pane === 'choices') choicesKey(e);
  else mainKey(e);
});

let searchTimer;
$('q').addEventListener('input', () => {
  closeConfirm();
  clearTimeout(searchTimer);
  searchTimer = setTimeout(load, 150);
});

list.addEventListener('click', (e) => {
  const li = e.target.closest('.ox-row');
  if (!li || e.target.closest('.forget')) return;
  select(list, li);
  activate(items.get(li.dataset.id));
});

$('open').addEventListener('click', openInOxkey);
$('open-login').addEventListener('click', () => port.postMessage({ type: 'open_login', id: choosing, choice: choices.entry() }));
$('add').addEventListener('click', () => port.postMessage({ type: 'form' }));
$('generate').addEventListener('click', () => port.postMessage({ type: 'generate_page' }));
$('f-reroll').addEventListener('click', () => port.postMessage({ type: 'generate' }));
$('f-cancel').addEventListener('click', () => show('main'));
$('f-save').addEventListener('click', () => port.postMessage(formValues()));
for (const [id, action] of [['primary', 'save'], ['keep', 'keep'], ['never', 'never'], ['later', 'later']]) {
  $(id).addEventListener('click', () => act(action));
}

// --- Status line and pairing ---

async function refresh() {
  const r = await ask('status');
  if (!r?.ok) { $('status').textContent = 'Error: ' + (r?.error ?? 'no answer'); return; }
  const { state, database, pairing } = r.result;
  showStatus(state, database);
  $('code').hidden = !(pairing?.code && !pairing.done && !pairing.error);
  $('code').textContent = `Pairing code: ${pairing?.code}`;
  if (pairing?.error) $('status').textContent = pairing.error === 'keyring'
    ? 'Pairing failed: Oxkey cannot reach a keyring. Start one (GNOME Keyring, KWallet, KeePassXC Secret Service) and try again.'
    : `Pairing failed: ${pairing.error}`;
  $('pair').hidden = state !== 'unpaired';
  // Keep polling while a pairing is waiting for the Mac app.
  if (pairing && !pairing.done && !pairing.error) setTimeout(refresh, 1000);
}

$('pair').addEventListener('click', async () => {
  $('pair').hidden = true;
  await ask('pair');
  refresh();
});

// Browsers assign the manifest's shortcuts only on first install and skip taken ones.
async function checkShortcuts() {
  const commands = await api.commands.getAll();
  $('keys').hidden = !commands.some((c) => !c.shortcut);
}

$('setkeys').addEventListener('click', () => {
  if (api.commands.openShortcutSettings) api.commands.openShortcutSettings(); // Firefox
  else api.tabs.create({ url: 'chrome://extensions/shortcuts' });
  window.close();
});

applyAccent();
// Rows stagger in only for the first list; later renders (typing) must not replay it.
document.body.classList.add('intro');
setTimeout(() => document.body.classList.remove('intro'), 700);
$('q').focus();
render();
load();
refresh();
checkShortcuts();
