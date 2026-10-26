import { OxkeyClient, OxkeyError } from './native.js';

const api = globalThis.browser ?? globalThis.chrome;

// Created lazily by nothing: OxkeyClient only connects on the first request,
// which only comes from a user action (popup open).
const client = new OxkeyClient({
  connect: () => api.runtime.connectNative('dev.oxkey.browser'),
  storage: api.storage.local,
});

let pairing = null; // {code, error} while/after a pairing attempt; never holds the secret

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
    else if (m.type === 'close') api.tabs.sendMessage(rec.tab, { type: 'dropdown-close', token }, to).catch(() => {});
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
    return result;
  });
  pendingQueue = run.catch(() => {});
  return run;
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
      const check = await client.request('check_login',
        { url, username, password, ...(generatedId ? { generated_id: generatedId } : {}) });
      if (check.kind === 'unchanged') return;
      if (check.kind === 'generated') {
        await client.request('save_login', { url, username, password, entry_id: check.entry_id });
        return;
      }
      if (check.kind === 'new') check.groups = (await client.request('groups')).root;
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

const cardView = (login, error = null) => (
  { type: 'view', site: new URL(login.url).host, username: login.username, check: login.check, error });

async function decide(login, m, port) {
  const to = { frameId: 0 };
  if (m.point) {
    // Pointer input: the page must show the card unobstructed at that point.
    const ok = await api.tabs.sendMessage(login.tab, { type: 'card-verify', token: login.id, point: m.point }, to).catch(() => false);
    if (ok !== true) return;
  }
  const { kind, candidates = [], generated_id: generatedId } = login.check;
  if (m.action === 'save') {
    const target = kind === 'new' ? {}
      : { entry_id: (candidates.find((c) => c.id === m.choice) ?? candidates[0])?.id };
    if (kind === 'new' && typeof m.choice === 'string') target.group_id = m.choice;
    try {
      await client.request('save_login', { url: login.url, username: login.username, password: login.password, ...target });
    } catch (e) {
      const state = failState(e.code);
      if (state === 'locked') client.request('unlock').catch(() => {});
      try { port.postMessage(cardView(login, state)); } catch { /* card closed */ }
      return;
    }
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
    return;
  }
  await withPending((list) => {
    const i = list.findIndex((p) => p.id === login.id);
    if (i < 0) return;
    if (m.action === 'later') list[i].card = false; // stays reachable in the popup
    else list.splice(i, 1);
  });
  api.tabs.sendMessage(login.tab, { type: 'card-close', token: login.id }, to).catch(() => {});
}

function cardPort(port, sender) {
  let login = null;
  let busy = false;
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
    } else if (m.type === 'act' && !busy) {
      busy = true; // one save per Enter, even when keys repeat
      await decide(login, m, port).finally(() => { busy = false; });
    }
  });
}

api.runtime.onConnect.addListener((port) => {
  const sender = port.sender ?? {};
  if (sender.id !== api.runtime.id || !isExtensionUrl(sender.url)) port.disconnect();
  else if (port.name === 'dropdown') dropdownPort(port, sender);
  else if (port.name === 'card') cardPort(port, sender);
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

api.commands?.onCommand.addListener(async (command, tab) => {
  if (command !== 'open-dropdown') return;
  tab ??= (await api.tabs.query({ active: true, currentWindow: true }))[0];
  // Every frame gets it; only the one whose focused field is known opens the dropdown.
  if (tab?.id !== undefined) api.tabs.sendMessage(tab.id, { type: 'open-dropdown' }).catch(() => {});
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
