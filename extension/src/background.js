import { OxkeyClient } from './native.js';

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

const dropdowns = new Map(); // token -> {tab, frameId, url, kind, port?, unlockAsked?}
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
  if (!['username', 'password', 'otp'].includes(msg.kind)) throw new Error('invalid');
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

async function view(rec) {
  const base = blank(rec, 'ready');
  try {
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

api.runtime.onConnect.addListener((port) => {
  const sender = port.sender ?? {};
  if (port.name !== 'dropdown' || sender.id !== api.runtime.id || !isExtensionUrl(sender.url)) {
    port.disconnect();
    return;
  }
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
});

// Lock, unlock or app exit while a dropdown is open: drop or reload what it shows.
let lastState = client.status.state;
client.addEventListener('status', () => {
  const { state } = client.status;
  const before = lastState;
  lastState = state;
  if (state === before) return;
  for (const rec of dropdowns.values()) {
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
