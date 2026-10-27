// The background with a fake extension API and a fake native host.
import { test } from 'node:test';
import assert from 'node:assert/strict';

const tick = () => new Promise((r) => setTimeout(r, 30));

function store(data = {}) {
  return {
    data,
    get: async (k) => (k in data ? { [k]: structuredClone(data[k]) } : {}),
    set: async (o) => { Object.assign(data, structuredClone(o)); },
    remove: async (k) => { delete data[k]; },
  };
}

const local = store({ pairing: { pairing_id: 'p1', secret: btoa('s'.repeat(32)) } });
const session = store();
const requests = []; // vault requests the host got, after hello/auth
const answers = {}; // type -> (request) => result, or {error}
const tabMessages = []; // [tabId, message, options]
let tabReply = () => undefined;
let host;
let connects = 0;
let onConnect;

function nativePort() {
  connects += 1;
  const listeners = [];
  const gone = [];
  host = {
    onMessage: { addListener: (l) => listeners.push(l) },
    onDisconnect: { addListener: (l) => gone.push(l) },
    emit: (m) => listeners.forEach((l) => l(m)),
    disconnect: () => gone.forEach((l) => l()),
    postMessage(m) {
      queueMicrotask(() => {
        let result;
        if (m.type === 'hello') result = { nonce: btoa('n'.repeat(32)) };
        else if (m.type === 'auth') result = { state: 'unlocked', database: 'Test.kdbx' };
        else { requests.push(m); result = answers[m.type]?.(m) ?? {}; }
        host.emit(result.error ? { id: m.id, ok: false, error: result.error } : { id: m.id, ok: true, result });
      });
    },
  };
  return host;
}

globalThis.chrome = {
  runtime: {
    id: 'ext',
    getURL: (p) => `chrome-extension://ext/${p}`,
    connectNative: nativePort,
    onConnect: { addListener: (l) => { onConnect = l; } },
    onMessage: { addListener: () => {} },
  },
  storage: { local, session },
  tabs: {
    query: async () => [{ id: 7, url: 'https://example.com/login' }],
    sendMessage: async (tab, m, o) => { tabMessages.push([tab, m, o]); return tabReply(m); },
  },
  alarms: { get: async () => ({}), create: () => {}, onAlarm: { addListener: () => {} } },
  action: { setBadgeText: () => {}, setBadgeBackgroundColor: () => {} },
};
await import('../src/background.js');

// An extension page's port as the background sees it.
function connect(name, url) {
  const listeners = [];
  const port = {
    name,
    sender: { id: 'ext', url },
    out: [],
    disconnected: false,
    postMessage: (m) => port.out.push(structuredClone(m)),
    disconnect: () => { port.disconnected = true; },
    onMessage: { addListener: (l) => listeners.push(l) },
    onDisconnect: { addListener: () => {} },
  };
  onConnect(port);
  port.send = (m) => listeners.forEach((l) => l(m));
  return port;
}

const POPUP = 'chrome-extension://ext/popup.html';

test('confirmed fill is refused from any page but the popup', async () => {
  for (const url of ['chrome-extension://ext/ui/dropdown.html', 'chrome-extension://ext/options.html', 'https://example.com/']) {
    const port = connect('popup', url);
    assert.ok(port.disconnected, url);
    port.send({ type: 'fill', entry_id: 'e1', confirmed: true });
  }
  await tick();
  assert.equal(requests.filter((r) => r.type === 'credentials').length, 0);
});

test('popup fill asks first for another site, then fills the active tab top frame', async () => {
  answers.credentials = (r) => (r.confirmed ? { username: 'me', password: 'pw' } : { error: 'site_mismatch' });
  tabReply = (m) => m.type === 'popup-fill';
  const port = connect('popup', POPUP);
  assert.ok(!port.disconnected);
  port.send({ type: 'fill', entry_id: 'e1' });
  await tick();
  assert.deepEqual(port.out.find((m) => m.type === 'confirm'), { type: 'confirm', entry_id: 'e1', site: 'example.com' });
  assert.equal(tabMessages.length, 0);

  port.send({ type: 'fill', entry_id: 'e1', confirmed: true });
  await tick();
  const credentials = requests.filter((r) => r.type === 'credentials').at(-1);
  assert.equal(credentials.url, 'https://example.com/login');
  assert.equal(credentials.confirmed, true);
  assert.deepEqual(tabMessages.at(-1),
    [7, { type: 'popup-fill', url: 'https://example.com/login', username: 'me', password: 'pw' }, { frameId: 0 }]);
  assert.ok(port.out.some((m) => m.type === 'filled'));
});

test('unlock re-checks parked logins: unchanged dropped, generated saved, the rest kept', async () => {
  connect('popup', POPUP).send({ type: 'list', query: '' }); // connected and unlocked
  await tick();
  const login = (id, username, tab = 7) => (
    { id, tab, url: 'https://example.com/login', username, password: 'pw', created: Date.now(), card: false });
  session.data.pending = [login('a', 'same'), login('b', 'gen'), login('c', 'new'), login('d', 'other', 8)];
  answers.check_login = (r) => ({ same: { kind: 'unchanged' }, gen: { kind: 'generated', entry_id: 'g1' } }[r.username]
    ?? { kind: 'new' });
  answers.groups = () => ({ root: { id: 'root', name: 'Root', children: [] } });
  const popup = connect('popup', POPUP);
  host.emit({ event: 'status', state: 'locked', database: 'Test.kdbx' });
  host.emit({ event: 'status', state: 'unlocked', database: 'Test.kdbx' });
  await tick();

  assert.deepEqual(session.data.pending.map((p) => [p.id, p.check.kind, p.card]), [['c', 'new', true], ['d', 'new', false]]);
  assert.deepEqual(requests.filter((r) => r.type === 'save_login').map((r) => r.entry_id), ['g1']);
  assert.ok(tabMessages.some(([tab, m]) => tab === 7 && m.type === 'card-show' && m.token === 'c'));
  assert.ok(!tabMessages.some(([, m]) => m.type === 'card-show' && m.token === 'd'));
  // The open popup heard the lock and sees the new list.
  assert.ok(popup.out.some((m) => m.type === 'status' && m.state === 'locked'));
  assert.deepEqual(popup.out.filter((m) => m.type === 'pending').at(-1).logins.map((l) => l.id), ['c', 'd']);
});

test('a disconnect during the re-check does not open a new connection', async () => {
  connect('popup', POPUP).send({ type: 'list', query: '' });
  await tick();
  const before = connects;
  const login = (id) => (
    { id, tab: 8, url: 'https://example.com/login', username: id, password: 'pw', created: Date.now(), card: false });
  session.data.pending = [login('x'), login('y')];
  const asked = [];
  answers.check_login = (r) => {
    // The app quits right after the first answer (once, so a reconnect cannot loop).
    if (!asked.length) queueMicrotask(() => host.disconnect());
    asked.push(r.username);
    return { kind: 'new' };
  };
  host.emit({ event: 'status', state: 'locked', database: 'Test.kdbx' });
  host.emit({ event: 'status', state: 'unlocked', database: 'Test.kdbx' });
  await tick();

  assert.equal(connects, before);
  assert.deepEqual(asked, ['x']);
  assert.deepEqual(session.data.pending.map((p) => [p.id, p.check]), [['x', undefined], ['y', undefined]]);
});
