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

api.runtime.onMessage.addListener((msg, sender, sendResponse) => {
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
