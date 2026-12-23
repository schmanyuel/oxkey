import { OxkeyClient, OxkeyError } from './native.js';
import { mentionsSite } from './site.js';

const api = globalThis.browser ?? globalThis.chrome;

// Created lazily by nothing: OxkeyClient only connects on the first request,
// which only comes from a user action (popup open).
const client = new OxkeyClient({
  connect: () => api.runtime.connectNative('dev.oxkey.browser'),
  storage: api.storage.local,
});

let pairing = null; // {code, error} while/after a pairing attempt; never holds the secret
const popups = new Set(); // open toolbar popups: {port, post, busy?, unlockAsked?}

function fromExtensionPage(sender) {
  return !sender.tab
    && sender.id === api.runtime.id
    && typeof sender.url === 'string'
    && sender.url.startsWith(api.runtime.getURL(''));
}

async function status() {
  const { pairing: stored } = await api.storage.local.get('pairing');
  if (!stored) return { state: 'unpaired', database: null, pairing };
  try {
    await client.request('status'); // connects + authenticates; refreshes client.status
  } catch (e) {
    if (e.code === 'unpaired') return { state: 'unpaired', database: null, pairing };
    if (e.code === 'app_unavailable' || e.code === 'disconnected' || e.code === 'timeout') {
      return { state: 'offline', database: null, pairing };
    }
    throw e;
  }
  return { ...client.status, pairing };
}

async function startPair() {
  if (pairing && !pairing.error && !pairing.done) return pairing;
  pairing = { code: null, error: null, done: false };
  const mine = pairing;
  client.addEventListener('paircode', (e) => (mine.code = e.detail), { once: true });
  client.pair().then(
    () => { mine.done = true; },
    (e) => { mine.error = e.code ?? 'invalid'; },
  );
  return mine;
}

// --- Dropdown under a page field ---
// A content script opens a dropdown with a random token. The tab, frame and URL come from the
// sender, never from the page. The dropdown iframe then claims the token over a port.

const dropdowns = new Map(); // token -> {tab, frameId, url, kind, port?, unlockAsked?, generated?}
const extensionScheme = new URL(api.runtime.getURL('')).protocol;
const isExtensionUrl = (url) => typeof url === 'string' && url.startsWith(extensionScheme);
const session = api.storage.session;

async function record(token) {
  if (!dropdowns.has(token)) {
    // The worker may have restarted since the content script opened the dropdown.
    const { [`dd:${token}`]: stored } = await session.get(`dd:${token}`);
    if (stored) dropdowns.set(token, stored);
  }
  return dropdowns.get(token);
}

function forget(token) {
  dropdowns.delete(token);
  session.remove(`dd:${token}`);
}

async function openDropdown(msg, sender) {
  if (!sender.tab || isExtensionUrl(sender.url) || typeof msg.token !== 'string') throw new Error('invalid');
  if (!['username', 'password', 'new-password', 'otp'].includes(msg.kind)) throw new Error('invalid');
  for (const [token, rec] of dropdowns) {
    if (rec.tab === sender.tab.id && rec.frameId === sender.frameId) forget(token);
  }
  const rec = { tab: sender.tab.id, frameId: sender.frameId ?? 0, url: sender.url, kind: msg.kind };
  dropdowns.set(msg.token, rec);
  await session.set({ [`dd:${msg.token}`]: rec });
  return {};
}

function failState(code) {
  if (code === 'locked' || code === 'unpaired') return code;
  if (code === 'app_unavailable' || code === 'disconnected' || code === 'timeout') return 'offline';
  return 'error';
}

const blank = (rec, state) => (
  { type: 'view', site: new URL(rec.url).host, kind: rec.kind, http: rec.url.startsWith('http:'), state, entries: [] });

// Generated passwords stay in memory only, from the preview until the fill.
const GENERATORS = [['password', 'Use strong password'], ['passphrase', 'Use passphrase']];

async function generatorRows(rec) {
  // `generate` works while the app is locked, the entry it creates does not
  if ((await client.request('status')).state !== 'unlocked') throw new OxkeyError('locked');
  const generated = {};
  for (const [kind] of GENERATORS) generated[kind] = (await client.request('generate', { kind })).password;
  rec.generated = generated;
  return [
    ...GENERATORS.map(([kind, title]) => ({ id: kind, title, preview: generated[kind] })),
    { id: 'options', title: 'Options…', username: 'Opens the generator in Oxkey' },
  ];
}

async function view(rec) {
  const base = blank(rec, 'ready');
  try {
    if (rec.kind === 'new-password') return { ...base, entries: await generatorRows(rec) };
    let { entries } = await client.request('entries_for_url', { url: rec.url });
    if (rec.kind === 'otp') {
      const { lastFilled = {} } = await session.get('lastFilled');
      const last = lastFilled[rec.tab];
      entries = entries.filter((e) => e.has_totp).sort((a, b) => (b.id === last) - (a.id === last));
      entries = await Promise.all(entries.map(async (e) => (
        { ...e, totp: await client.request('totp', { entry_id: e.id, url: rec.url }).catch(() => null) })));
    }
    return { ...base, entries };
  } catch (e) {
    const state = failState(e.code);
    if (state === 'locked' && !rec.unlockAsked) {
      rec.unlockAsked = true;
      client.request('unlock').catch(() => {}); // the unlocked status event reloads the list
    }
    return { ...base, state };
  }
}

async function send(rec) {
  const v = await view(rec);
  try { rec.port?.postMessage(v); } catch { /* dropdown closed meanwhile */ }
}

async function fillFromDropdown(token, rec, msg) {
  const to = { frameId: rec.frameId };
  if (msg.point) {
    // Pointer input: the page must show the dropdown unobstructed at that point.
    const ok = await api.tabs.sendMessage(rec.tab, { type: 'dropdown-verify', token, point: msg.point }, to).catch(() => false);
    if (ok !== true) return;
  }
  if (rec.kind === 'new-password') return fillGenerated(token, rec, msg.entry_id);
  const fields = { entry_id: msg.entry_id, url: rec.url };
  let values;
  try {
    values = rec.kind === 'otp'
      ? { code: (await client.request('totp', fields)).code }
      : await client.request('credentials', fields);
  } catch {
    return send(rec); // e.g. not_found after the entry was deleted: show the current list
  }
  await api.tabs.sendMessage(rec.tab, { type: 'fill', token, kind: rec.kind, ...values }, to).catch(() => {});
  const { lastFilled = {} } = await session.get('lastFilled');
  await session.set({ lastFilled: { ...lastFilled, [rec.tab]: msg.entry_id } });
}

// Saves the entry first, then fills every new-password field of the form, so a password on the
// page always exists in Oxkey. A later submit in this tab updates that entry (`generated`).
async function fillGenerated(token, rec, id) {
  const to = { frameId: rec.frameId };
  if (id === 'options') {
    client.request('open_generator').catch(() => {});
    return api.tabs.sendMessage(rec.tab, { type: 'dropdown-close', token }, to).catch(() => {});
  }
  const password = rec.generated?.[id];
  rec.generated = null; // a second Enter must not create a second entry
  if (!password) return;
  const username = await api.tabs.sendMessage(rec.tab, { type: 'dropdown-username', token }, to).catch(() => null);
  if (typeof username !== 'string') return; // dropdown gone
  let saved;
  try {
    saved = await client.request('save_login', { url: rec.url, username, password });
  } catch {
    return send(rec); // e.g. locked meanwhile: show it, new previews after the unlock
  }
  const { generated = {} } = await session.get('generated');
  await session.set({ generated: { ...generated, [rec.tab]: { entry_id: saved.entry_id, url: rec.url } } });
  await api.tabs.sendMessage(rec.tab, { type: 'fill', token, kind: rec.kind, password }, to).catch(() => {});
}

function dropdownPort(port, sender) {
  let token = null;
  let rec = null;
  port.onMessage.addListener(async (m) => {
    if (m?.type === 'hello' && !rec) {
      const found = await record(m.token);
      // A token works once, and only for a dropdown inside the tab that opened it.
      if (!found || found.port || found.claimed || found.tab !== sender.tab?.id) { port.disconnect(); return; }
      token = m.token;
      rec = found;
      rec.port = port;
      rec.claimed = true;
      port.postMessage(blank(rec, 'loading'));
      send(rec);
      return;
    }
    if (!rec) return;
    const to = { frameId: rec.frameId };
    if (m.type === 'reload') send(rec);
    else if (m.type === 'fill' && typeof m.entry_id === 'string') fillFromDropdown(token, rec, m);
    else if (m.type === 'open' && typeof m.entry_id === 'string') {
      client.request('open_entry', { entry_id: m.entry_id }).catch(() => {});
      api.tabs.sendMessage(rec.tab, { type: 'dropdown-close', token }, to).catch(() => {});
    } else if (m.type === 'close') api.tabs.sendMessage(rec.tab, { type: 'dropdown-close', token }, to).catch(() => {});
    else if (m.type === 'resize' && Number.isFinite(m.height)) {
      api.tabs.sendMessage(rec.tab, { type: 'dropdown-resize', token, height: m.height }, to).catch(() => {});
    }
  });
  port.onDisconnect.addListener(() => { if (token) forget(token); });
}

// --- Logins submitted on a page ---
// Pending logins live in storage.session only and expire after 30 minutes. Each has a random id,
// which is also the token of its save card.

const PENDING_MS = 30 * 60 * 1000;
const siteKey = (url) => new URL(url).host.replace(/^www\./, '');
let pendingQueue = Promise.resolve();

// Runs fn on the current list without expired logins; fn may change the list in place.
// Queued, so two submits cannot overwrite each other's changes.
function withPending(fn = () => {}) {
  const run = pendingQueue.then(async () => {
    const { pending = [] } = await session.get('pending');
    const list = pending.filter((p) => Date.now() - p.created < PENDING_MS);
    const result = fn(list);
    await session.set({ pending: list });
    api.action.setBadgeText({ text: list.length ? String(list.length) : '' });
    const logins = list.map(({ id, url, username }) => ({ id, site: new URL(url).host, username }));
    for (const p of popups) p.post({ type: 'pending', logins });
    return result;
  });
  pendingQueue = run.catch(() => {});
  return run;
}

// Asks the app about a submitted login. Null when nothing is left to decide: the login is
// already stored, or it was typed into the entry generated in this tab (which gets it silently).
// `options` go to every request (e.g. `reuse`).
async function checkLogin({ url, username, password, generatedId }, options) {
  const check = await client.request('check_login',
    { url, username, password, ...(generatedId ? { generated_id: generatedId } : {}) }, options);
  if (check.kind === 'unchanged') return null;
  if (check.kind === 'generated') {
    await client.request('save_login', { url, username, password, entry_id: check.entry_id }, options);
    return null;
  }
  // the login is stored for another site: offer to add this page to that entry
  if (check.kind === 'new' && check.candidates?.length) check.kind = 'elsewhere';
  if (['new', 'changed', 'elsewhere'].includes(check.kind)) { // the last two can also be saved as a new entry
    check.groups = (await client.request('groups', {}, options)).root;
    check.last_group = (await api.storage.local.get('lastGroup')).lastGroup;
  }
  return check;
}

async function submitted(msg, sender) {
  const { username, password } = msg;
  const url = sender.url;
  if (!sender.tab || typeof username !== 'string' || typeof password !== 'string' || !password) return;
  if (!/^https?:/.test(url)) return;
  const { neverHere = [] } = await api.storage.local.get('neverHere');
  if (neverHere.includes(siteKey(url))) return;
  const tab = sender.tab.id;
  const { generated = {} } = await session.get('generated');
  const generatedId = generated[tab]?.entry_id;
  const login = { id: crypto.randomUUID(), tab, url, username, password, created: Date.now(), generatedId, card: false };
  // Only an open, unlocked connection is asked; a submit never starts or unlocks the app.
  if (client.status.state === 'unlocked') {
    try {
      const check = await checkLogin(login);
      if (!check) return;
      login.check = check;
      login.card = true;
    } catch { /* locked meanwhile: it waits in the popup */ }
  }
  await withPending((list) => {
    // A second submit on the same site in this tab (e.g. after a typo) replaces the first.
    const i = list.findIndex((p) => p.tab === tab && siteKey(p.url) === siteKey(url));
    if (i >= 0) list.splice(i, 1);
    list.push(login);
  });
  if (login.card) api.tabs.sendMessage(tab, { type: 'card-show', token: login.id }, { frameId: 0 }).catch(() => {});
}

// A submit while Oxkey was locked or not yet connected is parked unchecked. Once the app is
// unlocked every pending login is asked again; a new card shows in the active tab. Only over the
// connection that reported the unlock: a disconnect meanwhile must not launch the app again.
async function recheckPending() {
  const logins = await withPending((list) => list.map((p) => ({ ...p })));
  if (!logins.length) return;
  const checks = new Map();
  for (const login of logins) {
    try { checks.set(login.id, await checkLogin(login, { reuse: true })); } catch { /* locked or gone: stays as it is */ }
  }
  const [active] = await api.tabs.query({ active: true, lastFocusedWindow: true }).catch(() => []);
  const show = await withPending((list) => {
    const fresh = [];
    for (const [id, check] of checks) {
      const i = list.findIndex((p) => p.id === id);
      if (i < 0) continue;
      if (!check) { list.splice(i, 1); continue; }
      // A login the user already put off ("Later") does not pop up again.
      if (!list[i].check && list[i].tab === active?.id) { list[i].card = true; fresh.push(id); }
      list[i].check = check;
    }
    return fresh.map((id) => list.find((p) => p.id === id));
  });
  for (const login of show) {
    api.tabs.sendMessage(login.tab, { type: 'card-show', token: login.id }, { frameId: 0 }).catch(() => {});
  }
}

// Before saving: show the entry the card would update (the picked candidate), or for a new login
// Oxkey's search for the site, to merge it into an existing entry by hand.
async function openLogin(login, choice) {
  const { kind, candidates = [] } = login.check;
  const id = kind === 'new' ? null : (candidates.find((c) => c.id === choice) ?? candidates[0])?.id;
  if (id) await client.request('open_entry', { entry_id: id });
  else await client.request('open_search', { query: new URL(login.url).host.replace(/^www\./, '') });
}

const cardView = (login, error = null) => (
  { type: 'view', site: new URL(login.url).host, username: login.username, check: login.check, error,
    ...(mentionsSite(login.url, login.password) ? { weak: true } : {}) });

const inTree = (g, id) => g?.id === id || !!g?.children?.some((c) => inTree(c, id));

// Applies a choice of the save card or the popup; `report(error)` shows a failed save there.
// True when the choice was applied. With `onSaved`, a saved login calls it instead of closing the card.
async function decide(login, m, report, onSaved) {
  const { kind, candidates = [], generated_id: generatedId } = login.check;
  let savedId;
  if (m.action === 'save' || (m.action === 'save_new' && (kind === 'changed' || kind === 'elsewhere'))) {
    const target = kind === 'new' || m.action === 'save_new' ? {}
      : { entry_id: (candidates.find((c) => c.id === m.choice) ?? candidates[0])?.id };
    if (!target.entry_id && typeof m.choice === 'string' && inTree(login.check.groups, m.choice)) target.group_id = m.choice;
    try {
      const type = kind === 'elsewhere' && target.entry_id ? 'add_login_url' : 'save_login';
      ({ entry_id: savedId } = await client.request(type, { url: login.url, username: login.username, password: login.password, ...target }));
    } catch (e) {
      const state = failState(e.code);
      if (state === 'locked') client.request('unlock').catch(() => {});
      report(state);
      return false;
    }
    if (target.group_id) await api.storage.local.set({ lastGroup: target.group_id });
    if (kind === 'replaces_existing') {
      // `denied` after a lock in between: the generated entry stays, no error.
      await client.request('discard_entry', { entry_id: generatedId }).catch(() => {});
      const { generated = {} } = await session.get('generated');
      delete generated[login.tab];
      await session.set({ generated });
    }
  } else if (m.action === 'never') {
    const { neverHere = [] } = await api.storage.local.get('neverHere');
    await api.storage.local.set({ neverHere: [...new Set([...neverHere, siteKey(login.url)])] });
  } else if (m.action !== 'keep' && m.action !== 'later') {
    return false;
  }
  await withPending((list) => {
    const i = list.findIndex((p) => p.id === login.id);
    if (i < 0) return;
    if (m.action === 'later') list[i].card = false; // stays reachable in the popup
    else list.splice(i, 1);
  });
  if (m.action === 'save' && onSaved) onSaved(savedId);
  else closeCard(login);
  return true;
}

const closeCard = (login) => api.tabs.sendMessage(login.tab, { type: 'card-close', token: login.id }, { frameId: 0 }).catch(() => {});

function cardPort(port, sender) {
  let login = null;
  let busy = false;
  let saved = false; // the "Saved" view shows; the card closes on `dismiss`
  let savedId = null;
  port.onMessage.addListener(async (m) => {
    if (m?.type === 'hello' && !login) {
      // The card shows again after each navigation, so a token is claimed once per card page.
      login = await withPending((list) => list.find((p) => p.id === m.token && p.card && p.tab === sender.tab?.id));
      if (!login) { port.disconnect(); return; }
      port.postMessage(cardView(login));
      return;
    }
    if (!login) return;
    if (m.type === 'resize' && Number.isFinite(m.height)) {
      api.tabs.sendMessage(login.tab, { type: 'card-resize', token: login.id, height: m.height }, { frameId: 0 }).catch(() => {});
    } else if (m.type === 'open_login' && !saved) {
      openLogin(login, m.choice).catch(() => {});
    } else if (m.type === 'open' && saved && savedId) {
      client.request('open_entry', { entry_id: savedId }).catch(() => {});
      saved = false;
      closeCard(login);
    } else if (m.type === 'dismiss') {
      if (saved) { saved = false; closeCard(login); }
    } else if (m.type === 'act' && !busy) {
      busy = true; // one save per Enter, even when keys repeat
      try {
        // Pointer input: the page must show the card unobstructed at that point.
        const verify = { type: 'card-verify', token: login.id, point: m.point };
        if (m.point && await api.tabs.sendMessage(login.tab, verify, { frameId: 0 }).catch(() => false) !== true) return;
        await decide(login, m, (error) => {
          try { port.postMessage(cardView(login, error)); } catch { /* card closed */ }
        }, (id) => {
          saved = true;
          savedId = id; // `busy` stays set: no second save
          try { port.postMessage({ type: 'view', done: 'saved' }); } catch { closeCard(login); }
        });
      } finally {
        busy = saved;
      }
    }
  });
}

// --- Toolbar popup ---
// Fills only the active tab's top frame, with the URL the browser reports for that tab. Only this
// port may send `confirmed` (fill an entry of another site), and only popup.html may open it.

const isPopup = (sender) => fromExtensionPage(sender) && sender.url.split(/[?#]/)[0] === api.runtime.getURL('popup.html');
const isId = (v) => typeof v === 'string' && v.length > 0;

// Some browsers (Search) have no "last focused window" while the popup is open, so ask by window too.
async function activeTab() {
  for (const where of [{ lastFocusedWindow: true }, { currentWindow: true }, {}]) {
    const tab = (await api.tabs.query({ active: true, ...where }).catch(() => [])).find((t) => t.id !== undefined && /^https?:/.test(t.url ?? ''));
    if (tab) return tab;
  }
  return null;
}

// The reason a request failed, for the popup's note; a locked app asks for Touch ID.
function popupFailure(e) {
  if (e.code === 'not_found') return 'gone';
  const state = failState(e.code);
  if (state === 'locked') client.request('unlock').catch(() => {}); // the unlocked status event reloads
  return state;
}

// Toolbar button and icon menu: the active tab's top frame turns its password field into a new
// one and opens the generator. Resolves to true, false (no password field) or undefined (page silent).
async function generateHere(tab) {
  try {
    return await api.tabs.sendMessage(tab.id, { type: 'generate-here', url: tab.url }, { frameId: 0 });
  } catch {
    return undefined;
  }
}

const POPUP = {
  // A password field on the page gets the generator; anywhere else the popup shows a new entry with
  // a generated password, so the toolbar can always make and save one.
  async generate_page(p) {
    const tab = await activeTab();
    if (tab && await generateHere(tab) === true) return p.post({ type: 'filled' }); // closes the popup
    return POPUP.form(p);
  },

  async list(p, { query }) {
    if (typeof query !== 'string') return;
    const tab = await activeTab();
    const site = tab && new URL(tab.url).host;
    try {
      let sections;
      if (query) {
        sections = [['', (await client.request('search', { query })).entries]];
      } else {
        const here = tab ? (await client.request('entries_for_url', { url: tab.url })).entries : [];
        const ids = new Set(here.map((e) => e.id));
        const recent = (await client.request('recent')).entries.filter((e) => !ids.has(e.id));
        sections = [['This site', here], ['Recent', recent]];
      }
      p.post({ type: 'entries', query, state: 'ready', site, sections });
    } catch (e) {
      // Searching while locked asks for Touch ID only once per popup.
      const state = p.unlockAsked && e.code === 'locked' ? 'locked' : popupFailure(e);
      if (state === 'locked') p.unlockAsked = true;
      p.post({ type: 'entries', query, state, site, sections: [] });
    }
  },

  async fill(p, { entry_id: id, confirmed }) {
    if (!isId(id)) return;
    const tab = await activeTab();
    if (!tab) return p.post({ type: 'note', note: 'nopage' });
    let values;
    try {
      values = await client.request('credentials', { entry_id: id, url: tab.url, ...(confirmed === true ? { confirmed } : {}) });
    } catch (e) {
      if (e.code === 'site_mismatch') return p.post({ type: 'confirm', entry_id: id, site: new URL(tab.url).host });
      return p.post({ type: 'note', note: popupFailure(e) });
    }
    const { username, password } = values;
    let filled;
    try {
      filled = await api.tabs.sendMessage(tab.id, { type: 'popup-fill', url: tab.url, username, password }, { frameId: 0 });
    } catch {
      return p.post({ type: 'note', note: 'unreachable' }); // no content script in the page (reload it)
    }
    if (filled !== true) return p.post({ type: 'note', note: filled === undefined ? 'unreachable' : 'nofill' });
    const { lastFilled = {} } = await session.get('lastFilled');
    await session.set({ lastFilled: { ...lastFilled, [tab.id]: id } });
    p.post({ type: 'filled' });
  },

  // An entry, or Oxkey's search for `query` (what the popup shows when nothing is selected).
  async open(p, { entry_id: id, query }) {
    if (isId(id)) await client.request('open_entry', { entry_id: id });
    else await client.request('open_search', { query: typeof query === 'string' ? query : '' });
  },

  async open_login(p, { id, choice }) {
    const login = await withPending((list) => list.find((x) => x.id === id && x.check));
    if (login) await openLogin(login, choice).catch(() => {});
  },

  async copy(p, { entry_id: id, field }) {
    if (!isId(id) || !['username', 'password', 'totp'].includes(field)) return;
    try {
      await client.request('copy', { entry_id: id, field });
      p.post({ type: 'note', note: 'copied' });
    } catch (e) {
      p.post({ type: 'note', note: e.code === 'not_found' && field === 'totp' ? 'nototp' : popupFailure(e) });
    }
  },

  // New entry form: title and URL from the tab (the port stays), a generated password.
  async form(p) {
    const tab = await activeTab();
    const at = tab && new URL(tab.url);
    try {
      const { root } = await client.request('groups');
      const { password } = await client.request('generate', { kind: 'password' });
      const { lastGroup } = await api.storage.local.get('lastGroup');
      p.post({ type: 'form', title: at ? at.host.replace(/^www\./, '') : '', url: at ? at.origin : '', password, groups: root, last_group: lastGroup });
    } catch (e) {
      p.post({ type: 'note', note: popupFailure(e) });
    }
  },

  async generate(p) {
    try {
      p.post({ type: 'password', password: (await client.request('generate', { kind: 'password' })).password });
    } catch (e) {
      p.post({ type: 'note', note: popupFailure(e) });
    }
  },

  async save(p, { title, url, username, password, group_id: group }) {
    if (![title, url, username, password].every((v) => typeof v === 'string') || !password) return;
    try {
      await client.request('save_login', { title, url, username, password, ...(isId(group) ? { group_id: group } : {}) });
      if (isId(group)) await api.storage.local.set({ lastGroup: group });
      p.post({ type: 'saved' });
    } catch (e) {
      p.post({ type: 'note', note: e.code === 'invalid' ? 'badurl' : popupFailure(e) });
    }
  },

  // A pending login: check it now (the app may have changed since), then the card's choices.
  async pending(p, { id }) {
    const login = await withPending((list) => list.find((x) => x.id === id));
    if (!login) return;
    let check;
    try {
      check = await checkLogin(login);
    } catch (e) {
      return p.post({ type: 'note', note: popupFailure(e) });
    }
    await withPending((list) => {
      const i = list.findIndex((x) => x.id === id);
      if (i >= 0 && check) list[i].check = check;
      else if (i >= 0) list.splice(i, 1);
    });
    if (!check) return p.post({ type: 'note', note: 'stored' });
    p.post({ type: 'choices', id, ...cardView({ ...login, check }) });
  },

  async forget(p, { id }) {
    const login = await withPending((list) => list.find((x) => x.id === id));
    if (!login) return;
    await withPending((list) => {
      const i = list.findIndex((x) => x.id === id);
      if (i >= 0) list.splice(i, 1);
    });
    closeCard(login);
  },

  async act(p, m) {
    const login = await withPending((list) => list.find((x) => x.id === m.id && x.check));
    if (!login || p.busy) return;
    p.busy = true; // one save per Enter, even when keys repeat
    try {
      const done = await decide(login, m, (error) => p.post({ type: 'choices', id: login.id, ...cardView(login, error) }));
      if (done) p.post({ type: 'decided', action: m.action });
    } finally {
      p.busy = false;
    }
  },
};

function popupPort(port) {
  const p = {
    port,
    post: (m) => { try { port.postMessage(m); } catch { /* popup closed */ } },
  };
  popups.add(p);
  port.onDisconnect.addListener(() => popups.delete(p));
  port.onMessage.addListener((m) => {
    if (Object.hasOwn(POPUP, m?.type)) POPUP[m.type](p, m).catch(() => p.post({ type: 'note', note: 'error' }));
  });
  withPending(); // sends the pending logins
}

api.runtime.onConnect.addListener((port) => {
  const sender = port.sender ?? {};
  if (sender.id !== api.runtime.id || !isExtensionUrl(sender.url)) port.disconnect();
  else if (port.name === 'dropdown') dropdownPort(port, sender);
  else if (port.name === 'card') cardPort(port, sender);
  else if (port.name === 'passkey') passkeyPort(port, sender);
  else if (port.name === 'popup' && isPopup(sender)) popupPort(port);
  else port.disconnect();
});

// Expired logins leave the list (and the badge) even when nothing else reads it.
api.alarms.get('pending').then((a) => a ?? api.alarms.create('pending', { periodInMinutes: 5 }));
api.alarms.onAlarm.addListener((a) => { if (a.name === 'pending') withPending(); });
api.action.setBadgeBackgroundColor?.({ color: '#e0661a' });

// Lock, unlock or app exit while a dropdown is open: drop or reload what it shows.
let lastState = client.status.state;
client.addEventListener('status', () => {
  const { state } = client.status;
  const before = lastState;
  lastState = state;
  if (state === before) return;
  for (const p of popups) p.post({ type: 'status', ...client.status });
  if (state === 'unlocked') recheckPending().catch(() => {});
  for (const rec of dropdowns.values()) {
    if (state !== 'unlocked') rec.generated = null;
    if (!rec.port) continue;
    // From unknown/offline to unlocked is the first answer of a request still running.
    if (state === 'unlocked') { if (before === 'locked') send(rec); continue; }
    try {
      rec.port.postMessage(blank(rec, state === 'locked' ? 'locked' : 'offline'));
    } catch { /* closed */ }
  }
});

// A page's navigator.credentials.get(): the app signs with a passkey for the site, after Touch ID.
// null = none (or locked, or declined): the page-world hook then calls the browser's own.
// With several passkeys for the site a small window asks which account signs in.
// {cancelled: true} = the user said no (the page gets NotAllowedError).
async function passkeySignIn(msg, sender) {
  if (typeof msg.rpId !== 'string' || typeof msg.clientDataHash !== 'string') return null;
  const site = { url: sender.url, rp_id: msg.rpId };
  const allow_ids = Array.isArray(msg.allow) ? msg.allow.filter((a) => typeof a === 'string') : [];
  const { passkeys } = await client.request('passkey_list', { ...site, allow_ids });
  if (!passkeys.length) return null;
  const entry_id = passkeys.length === 1 ? passkeys[0].entry_id
    : await pickPasskey(sender.tab.id, msg.rpId, passkeys.map((p) => ({
      // the account is what tells them apart; the entry title only when it says more than the site
      id: p.entry_id, title: p.username || p.title, sub: p.username && p.title !== msg.rpId ? p.title : '',
    })));
  if (!entry_id) return { cancelled: true };
  return asked(client.request('passkey_assert', { ...site, allow_ids, entry_id, client_data_hash: msg.clientDataHash }));
}

// The app may still be showing its Touch ID sheet when the request times out or the connection
// drops; handing the page to the browser then stacks the browser's dialog on top of it.
const asked = (request) => request.catch((e) => {
  if (e?.code === 'timeout' || e?.code === 'disconnected') return { cancelled: true };
  throw e;
});

// --- Passkey picker card ---
// Shown like the save card: an extension page in an iframe at the top right of the page, which
// the page can neither read nor restyle. Its URL holds a random token that the card claims over
// a port; the content script verifies pointer clicks, and removing the card cancels.

const PICK_MS = 120000;
const pickers = new Map(); // token -> {tab, site, options, done}
const toCard = (tab, m) => api.tabs.sendMessage(tab, m, { frameId: 0 }).catch(() => false);

function pickPasskey(tab, site, options, saved = false) {
  const token = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, '0')).join('');
  return new Promise((resolve) => {
    let finished = false;
    const done = (id) => {
      if (finished) return;
      finished = true;
      clearTimeout(timer);
      pickers.delete(token);
      toCard(tab, { type: 'card-close', token });
      resolve(id);
    };
    const timer = setTimeout(() => done(null), PICK_MS);
    pickers.set(token, { token, tab, site, options, saved, done });
    toCard(tab, { type: 'card-show', token, page: 'ui/passkey.html' });
  });
}

function passkeyPort(port, sender) {
  let picker = null;
  port.onMessage.addListener(async (m) => {
    if (m?.type === 'hello' && !picker) {
      const found = pickers.get(m.token);
      if (found && found.tab === sender.tab?.id) {
        picker = found;
        port.postMessage({ type: 'view', site: picker.site, options: picker.options, ...(picker.saved ? { saved: true } : {}) });
      } else {
        port.disconnect();
      }
    } else if (!picker) {
      return; // the token was not claimed
    } else if (m.type === 'resize' && Number.isFinite(m.height)) {
      toCard(picker.tab, { type: 'card-resize', token: picker.token, height: m.height });
    } else if (m.type === 'choose' && picker.options.some((o) => o.id === m.entry_id)) {
      // Pointer input: the page must show the card unobstructed at that point.
      if (m.point && await toCard(picker.tab, { type: 'card-verify', token: picker.token, point: m.point }) !== true) return;
      picker.done(m.entry_id);
    } else if (m.type === 'cancel') {
      picker.done(null);
    }
  });
  port.onDisconnect.addListener(() => picker?.done(null));
}

// A page's navigator.credentials.create(): the app makes a passkey entry after Touch ID.
// {excluded: true} = the user already has one of the excluded credentials (the page gets
// InvalidStateError); null = not handled (locked, declined): the browser's own `create`.
async function passkeyCreate(msg, sender) {
  if (typeof msg.rpId !== 'string') return null;
  const site = { url: sender.url, rp_id: msg.rpId };
  const exclude = Array.isArray(msg.exclude) ? msg.exclude.filter((a) => typeof a === 'string') : [];
  if (exclude.length) {
    const { passkeys } = await client.request('passkey_list', { ...site, allow_ids: exclude });
    if (passkeys.length) return { excluded: true };
  }
  const text = (v) => (typeof v === 'string' ? v : '');
  const created = await asked(client.request('passkey_create', {
    ...site, rp_name: text(msg.rpName), user_name: text(msg.userName), user_handle: text(msg.userHandle),
  }));
  // Confirm like the save card does; the page gets its answer without waiting for it to close.
  if (created && !created.cancelled) pickPasskey(sender.tab.id, msg.rpId, [], true);
  return created;
}

api.commands?.onCommand.addListener(async (command, tab) => {
  if (command !== 'open-dropdown') return;
  tab ??= (await api.tabs.query({ active: true, currentWindow: true }))[0];
  // Every frame gets it; only the one whose focused field is known opens the dropdown.
  if (tab?.id !== undefined) api.tabs.sendMessage(tab.id, { type: 'open-dropdown' }).catch(() => {});
});

// Right click on the toolbar icon: the same as the popup's button, for the tab it was clicked in.
api.runtime.onInstalled?.addListener(() => {
  api.contextMenus?.create({ id: 'generate-password', title: 'New password for this page', contexts: ['action'] });
});
api.contextMenus?.onClicked.addListener((info, tab) => {
  if (info.menuItemId !== 'generate-password') return;
  const open = () => api.action?.openPopup?.()?.catch?.(() => {}); // no field to fill: the popup's new entry
  if (tab?.id !== undefined && /^https?:/.test(tab.url ?? '')) generateHere(tab).then((done) => { if (done !== true) open(); });
  else open();
});

api.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (msg?.type === 'dropdown-open') {
    openDropdown(msg, sender).then(
      () => sendResponse({ ok: true }),
      () => sendResponse({ ok: false, error: 'invalid' }),
    );
    return true;
  }
  if (msg?.type === 'submitted' && !isExtensionUrl(sender.url)) {
    submitted(msg, sender).catch(() => {});
    return false;
  }
  if ((msg?.type === 'webauthn-get' || msg?.type === 'webauthn-create')
      && sender.tab && sender.frameId === 0 && !isExtensionUrl(sender.url)) {
    (msg.type === 'webauthn-get' ? passkeySignIn : passkeyCreate)(msg, sender)
      .then(sendResponse, (e) => sendResponse(e?.code === 'denied' ? { cancelled: true } : null));
    return true;
  }
  if (msg?.type === 'card-pending' && sender.tab && sender.frameId === 0 && !isExtensionUrl(sender.url)) {
    withPending((list) => list.find((p) => p.tab === sender.tab.id && p.card)?.id).then(
      (token) => sendResponse(token ? { token } : null),
      () => sendResponse(null),
    );
    return true;
  }
  if (msg?.to !== 'oxkey' || !fromExtensionPage(sender)) return false;
  const run = msg.type === 'status' ? status()
    : msg.type === 'pair' ? startPair()
    : Promise.reject(new Error('unknown type'));
  run.then(
    (r) => sendResponse({ ok: true, result: r }),
    (e) => sendResponse({ ok: false, error: e.code ?? 'invalid' }),
  );
  return true; // async response
});
