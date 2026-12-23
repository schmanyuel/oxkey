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
let onMessage;
let onInstalled;
let onMenu;
const menus = [];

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
    onMessage: { addListener: (l) => { onMessage = l; } },
    onInstalled: { addListener: (l) => { onInstalled = l; } },
  },
  contextMenus: { create: (o) => menus.push(o), onClicked: { addListener: (l) => { onMenu = l; } } },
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
function connect(name, url, tab) {
  const listeners = [];
  const gone = [];
  const port = {
    name,
    sender: { id: 'ext', url, tab },
    out: [],
    disconnected: false,
    postMessage: (m) => port.out.push(structuredClone(m)),
    disconnect: () => { port.disconnected = true; },
    onMessage: { addListener: (l) => listeners.push(l) },
    onDisconnect: { addListener: (l) => gone.push(l) },
  };
  onConnect(port);
  port.send = (m) => listeners.forEach((l) => l(m));
  port.close = () => gone.forEach((l) => l()); // the page behind it went away
  return port;
}

const POPUP = 'chrome-extension://ext/popup.html';

// A content script's message as the background answers it.
const fromPage = (msg, sender) => new Promise((resolve) => {
  assert.equal(onMessage(msg, sender, resolve), true);
});

test('passkey sign-in: the site comes from the sender, the first passkey signs, none gives null', async () => {
  const sender = { tab: { id: 7 }, frameId: 0, url: 'https://login.example.com/signin' };
  const msg = { type: 'webauthn-get', rpId: 'example.com', allow: ['c'], clientDataHash: 'aGFzaA==' };
  const assertion = { credential_id: 'c', user_handle: '', authenticator_data: 'YQ==', signature: 'Yg==' };
  answers.passkey_list = () => ({ passkeys: [{ entry_id: 'e1', title: 'T', username: 'u', credential_id: 'c' }] });
  answers.passkey_assert = () => assertion;
  requests.length = 0;

  assert.deepEqual(await fromPage({ ...msg, url: 'https://evil.com/' }, sender), assertion);
  assert.deepEqual(requests.map((r) => [r.type, r.url, r.rp_id]), [
    ['passkey_list', 'https://login.example.com/signin', 'example.com'],
    ['passkey_assert', 'https://login.example.com/signin', 'example.com'],
  ]);
  assert.deepEqual(requests[0].allow_ids, ['c']);
  assert.equal(requests[1].entry_id, 'e1');
  assert.equal(requests[1].client_data_hash, 'aGFzaA==');

  // the user said no at Touch ID: the page gets "cancelled", not the browser's dialog
  answers.passkey_assert = () => ({ error: 'denied' });
  assert.deepEqual(await fromPage(msg, sender), { cancelled: true });

  answers.passkey_list = () => ({ passkeys: [] });
  requests.length = 0;
  assert.equal(await fromPage(msg, sender), null);
  assert.deepEqual(requests.map((r) => r.type), ['passkey_list']);

  answers.passkey_list = () => ({ error: 'locked' });
  assert.equal(await fromPage(msg, sender), null);
});

test('several passkeys: a card in the page asks, the choice signs, esc or removal cancels', async () => {
  const sender = { tab: { id: 7 }, frameId: 0, url: 'https://login.example.com/signin' };
  const msg = { type: 'webauthn-get', rpId: 'example.com', allow: [], clientDataHash: 'aGFzaA==' };
  const assertion = { credential_id: 'd', user_handle: '', authenticator_data: 'YQ==', signature: 'Yg==' };
  answers.passkey_list = () => ({ passkeys: [
    { entry_id: 'e1', title: 'Work', username: 'a@example.com', credential_id: 'c' },
    { entry_id: 'e2', title: 'Private', username: 'b@example.com', credential_id: 'd' },
  ] });
  answers.passkey_assert = () => assertion;
  let clickChecked = true;
  tabReply = (m) => (m.type === 'card-verify' ? clickChecked : undefined);
  const ask = async () => {
    requests.length = 0;
    tabMessages.length = 0;
    const result = fromPage(msg, sender);
    await tick();
    const [tab, shown, options] = tabMessages.find(([, m]) => m.type === 'card-show');
    assert.deepEqual([tab, shown.page, options], [7, 'ui/passkey.html', { frameId: 0 }]);
    const port = connect('passkey', `chrome-extension://ext/ui/passkey.html#${shown.token}`, { id: 7 });
    port.send({ type: 'hello', token: shown.token });
    return { result, port, token: shown.token };
  };
  const sent = (type) => tabMessages.filter(([, m]) => m.type === type).map(([, m]) => m);

  // choose: the card shows both, a click the page covers does not count, the entry signs
  let { result, port, token } = await ask();
  assert.ok(!port.disconnected);
  assert.deepEqual(port.out[0], { type: 'view', site: 'example.com', options: [
    { id: 'e1', title: 'a@example.com', sub: 'Work' },
    { id: 'e2', title: 'b@example.com', sub: 'Private' },
  ] });
  port.send({ type: 'resize', height: 140 });
  assert.deepEqual(sent('card-resize'), [{ type: 'card-resize', token, height: 140 }]);
  port.send({ type: 'choose', entry_id: 'nope' }); // not offered: ignored
  clickChecked = false;
  port.send({ type: 'choose', entry_id: 'e2', point: { x: 5, y: 6 } });
  await tick();
  assert.deepEqual(sent('card-verify'), [{ type: 'card-verify', token, point: { x: 5, y: 6 } }]);
  assert.equal(requests.some((r) => r.type === 'passkey_assert'), false);
  clickChecked = true;
  port.send({ type: 'choose', entry_id: 'e2', point: { x: 5, y: 6 } });
  assert.deepEqual(await result, assertion);
  assert.deepEqual(requests.map((r) => [r.type, r.entry_id]), [['passkey_list', undefined], ['passkey_assert', 'e2']]);
  assert.deepEqual(sent('card-close'), [{ type: 'card-close', token }]);

  // keyboard acts at once; esc and removing the card cancel, nothing is signed
  ({ result, port } = await ask());
  port.send({ type: 'choose', entry_id: 'e1' });
  assert.deepEqual(await result, assertion);
  ({ result, port } = await ask());
  port.send({ type: 'cancel' });
  assert.deepEqual(await result, { cancelled: true });
  assert.deepEqual(requests.map((r) => r.type), ['passkey_list']);
  ({ result, port } = await ask());
  port.close();
  assert.deepEqual(await result, { cancelled: true });

  // a frame of another tab, or an unknown token, gets nothing
  ({ result, port, token } = await ask());
  const other = connect('passkey', `chrome-extension://ext/ui/passkey.html#${token}`, { id: 8 });
  other.send({ type: 'hello', token });
  assert.ok(other.disconnected);
  const stray = connect('passkey', 'chrome-extension://ext/ui/passkey.html#bogus', { id: 7 });
  stray.send({ type: 'hello', token: 'bogus' });
  assert.ok(stray.disconnected);
  port.send({ type: 'cancel' });
  await result;
  tabReply = () => undefined;
  tabMessages.length = 0; // later tests count their own
});

test('passkey create: the site comes from the sender, an excluded credential stops it', async () => {
  const sender = { tab: { id: 7 }, frameId: 0, url: 'https://login.example.com/register' };
  const msg = { type: 'webauthn-create', rpId: 'example.com', rpName: 'Example', userName: 'me', userHandle: 'dXNlcg', exclude: [] };
  const made = { entry_id: 'e9', credential_id: 'c', authenticator_data: 'YQ==', public_key: 'Yg==', attestation_object: 'Yw==' };
  answers.passkey_create = () => made;
  requests.length = 0;

  tabMessages.length = 0;
  assert.deepEqual(await fromPage({ ...msg, url: 'https://evil.com/' }, sender), made);
  assert.deepEqual(requests.map((r) => r.type), ['passkey_create']);
  // a "saved" card confirms it; the card page closes itself with `cancel`
  const [, shown] = tabMessages.find(([, m]) => m.type === 'card-show');
  assert.equal(shown.page, 'ui/passkey.html');
  const port = connect('passkey', `chrome-extension://ext/ui/passkey.html#${shown.token}`, { id: 7 });
  port.send({ type: 'hello', token: shown.token });
  assert.equal(port.out.at(-1).saved, true);
  port.send({ type: 'cancel' });
  await tick();
  assert.ok(tabMessages.some(([, m]) => m.type === 'card-close' && m.token === shown.token));
  tabMessages.length = 0;
  assert.deepEqual(
    [requests[0].url, requests[0].rp_id, requests[0].rp_name, requests[0].user_name, requests[0].user_handle],
    ['https://login.example.com/register', 'example.com', 'Example', 'me', 'dXNlcg'],
  );

  answers.passkey_list = () => ({ passkeys: [{ entry_id: 'e1', credential_id: 'c' }] });
  requests.length = 0;
  assert.deepEqual(await fromPage({ ...msg, exclude: ['c'] }, sender), { excluded: true });
  assert.deepEqual(requests.map((r) => r.type), ['passkey_list']);
  assert.deepEqual(requests[0].allow_ids, ['c']);

  answers.passkey_create = () => ({ error: 'denied' });
  assert.deepEqual(await fromPage(msg, sender), { cancelled: true });
});

test('passkey sign-in is refused for subframes, extension pages and bad requests', async () => {
  const msg = { type: 'webauthn-get', rpId: 'example.com', allow: [], clientDataHash: 'aGFzaA==' };
  requests.length = 0;
  for (const sender of [
    { tab: { id: 7 }, frameId: 3, url: 'https://example.com/' },
    { tab: { id: 7 }, frameId: 0, url: 'chrome-extension://ext/popup.html' },
    { frameId: 0, url: 'https://example.com/' },
  ]) {
    assert.equal(onMessage(msg, sender, () => {}), false);
  }
  const ok = { tab: { id: 7 }, frameId: 0, url: 'https://example.com/' };
  assert.equal(await fromPage({ ...msg, clientDataHash: undefined }, ok), null);
  assert.deepEqual(requests, []);
});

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

test('popup fill tells a page without a form from one that does not answer', async () => {
  answers.credentials = () => ({ username: 'me', password: 'pw' });
  const port = connect('popup', POPUP);
  for (const [reply, note] of [[() => false, 'nofill'], [() => undefined, 'unreachable']]) {
    tabReply = reply;
    port.send({ type: 'fill', entry_id: 'e1', confirmed: true });
    await tick();
    assert.equal(port.out.filter((m) => m.type === 'note').at(-1).note, note);
  }
  tabReply = (m) => m.type === 'popup-fill';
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

// A save card on tab 9 for a parked login.
async function cardFor(id) {
  session.data.pending = [{ id, tab: 9, url: 'https://example.com/login', username: 'me', password: 'pw',
    created: Date.now(), card: true, check: { kind: 'new', groups: [] } }];
  tabMessages.length = 0;
  const card = connect('card', 'chrome-extension://ext/card.html', { id: 9 });
  card.send({ type: 'hello', token: id });
  await tick();
  return card;
}
const closes = () => tabMessages.filter(([, m]) => m.type === 'card-close');

test('save card: a saved login shows "saved", closes on dismiss, ignores a second save', async () => {
  const card = await cardFor('s1');
  requests.length = 0;
  card.send({ type: 'act', action: 'save', choice: 'root' });
  await tick();
  card.send({ type: 'act', action: 'save', choice: 'root' }); // key repeat while the view shows
  await tick();
  assert.deepEqual(card.out.at(-1), { type: 'view', done: 'saved' });
  assert.equal(requests.filter((r) => r.type === 'save_login').length, 1);
  assert.equal(closes().length, 0);
  assert.deepEqual(session.data.pending, []);

  card.send({ type: 'dismiss' });
  card.send({ type: 'dismiss' });
  await tick();
  assert.deepEqual(closes().map(([, m]) => m.token), ['s1']);
});

test('save card: open asks the app to show the saved entry and closes the card', async () => {
  answers.save_login = () => ({ kind: 'created', entry_id: 'new1' });
  const card = await cardFor('s1');
  card.send({ type: 'open' }); // nothing saved yet
  await tick();
  assert.equal(requests.filter((r) => r.type === 'open_entry').length, 0);
  card.send({ type: 'act', action: 'save', choice: 'root' });
  await tick();
  card.send({ type: 'open' });
  await tick();
  assert.deepEqual(requests.filter((r) => r.type === 'open_entry').map((r) => r.entry_id), ['new1']);
  delete answers.save_login;
  assert.deepEqual(closes().map(([, m]) => m.token), ['s1']);
});

test('save card: open before saving shows the picked entry, or searches the site for a new login', async () => {
  const card = await cardFor('s1');
  requests.length = 0;
  card.send({ type: 'open_login', choice: 'root' });
  await tick();
  assert.deepEqual(requests.map((r) => [r.type, r.query]), [['open_search', 'example.com']]);
  session.data.pending[0].check = { kind: 'changed', candidates: [{ id: 'c1' }, { id: 'c2' }] };
  const second = connect('card', 'chrome-extension://ext/card.html', { id: 9 });
  second.send({ type: 'hello', token: 's1' });
  await tick();
  requests.length = 0;
  second.send({ type: 'open_login', choice: 'c2' });
  await tick();
  assert.deepEqual(requests.map((r) => [r.type, r.entry_id]), [['open_entry', 'c2']]);
  assert.equal(closes().length, 0, 'the card stays so the login can still be saved');
});

test('save card: Save as new creates an entry in the picked group when the site already has one', async () => {
  await cardFor('s1');
  session.data.pending[0].check = { kind: 'changed', candidates: [{ id: 'c1' }], last_group: 'g2',
    groups: { id: 'root', children: [{ id: 'g2', children: [] }] } };
  const card = connect('card', 'chrome-extension://ext/card.html', { id: 9 });
  card.send({ type: 'hello', token: 's1' });
  await tick();
  requests.length = 0;
  answers.save_login = () => ({ entry_id: 'n1' });
  card.send({ type: 'act', action: 'save_new', choice: 'g2' });
  await tick();
  delete answers.save_login;
  const [save] = requests.filter((r) => r.type === 'save_login');
  assert.equal(save.entry_id, undefined);
  assert.equal(save.group_id, 'g2');
});

test('save card: dismiss without a save does nothing; never and later close at once', async () => {
  let card = await cardFor('s2');
  card.send({ type: 'dismiss' });
  await tick();
  assert.equal(closes().length, 0);
  for (const action of ['never', 'later']) {
    card = await cardFor(`s-${action}`);
    card.send({ type: 'act', action });
    await tick();
    assert.equal(closes().length, 1, action);
    assert.ok(!card.out.some((m) => m.done), action);
  }
});

test('popup save still answers decided and sends card-close at once', async () => {
  session.data.pending = [{ id: 'p1', tab: 9, url: 'https://example.com/login', username: 'me', password: 'pw',
    created: Date.now(), card: false, check: { kind: 'new', groups: [] } }];
  tabMessages.length = 0;
  const popup = connect('popup', POPUP);
  popup.send({ type: 'act', id: 'p1', action: 'save' });
  await tick();
  assert.ok(popup.out.some((m) => m.type === 'decided' && m.action === 'save'));
  assert.equal(closes().length, 1);
  assert.ok(!popup.out.some((m) => m.done));
});

test('new password from the popup: the active tab top frame gets generate-here, the popup closes', async () => {
  const port = connect('popup', POPUP);
  tabReply = (m) => m.type === 'generate-here';
  port.send({ type: 'generate_page' });
  await tick();
  assert.deepEqual(tabMessages.at(-1), [7, { type: 'generate-here', url: 'https://example.com/login' }, { frameId: 0 }]);
  assert.ok(port.out.some((m) => m.type === 'filled'));
  // no password field, or a page that does not answer: a new entry with a generated password
  answers.groups = () => ({ root: { id: 'root', name: 'Root', children: [] } });
  answers.generate = () => ({ password: 'Gen3rated' });
  for (const reply of [() => false, () => undefined]) {
    tabReply = reply;
    port.send({ type: 'generate_page' });
    await tick();
    const form = port.out.filter((m) => m.type === 'form').at(-1);
    assert.deepEqual([form.title, form.url, form.password], ['example.com', 'https://example.com', 'Gen3rated']);
  }
  tabReply = (m) => m.type === 'popup-fill';
});

test('right click on the icon: a menu entry that does the same for the clicked tab', async () => {
  onInstalled();
  assert.deepEqual(menus, [{ id: 'generate-password', title: 'New password for this page', contexts: ['action'] }]);
  tabReply = (m) => m.type === 'generate-here';
  onMenu({ menuItemId: 'other' }, { id: 7, url: 'https://example.com/login' });
  onMenu({ menuItemId: 'generate-password' }, { id: 7, url: 'https://example.com/login' });
  await tick();
  assert.deepEqual(tabMessages.at(-1), [7, { type: 'generate-here', url: 'https://example.com/login' }, { frameId: 0 }]);
  tabReply = (m) => m.type === 'popup-fill';
});

test('save card: a login known from another site adds the URL to that entry, or saves a new one', async () => {
  answers.check_login = () => ({ kind: 'new', candidates: [{ id: 'k1', title: 'Shop', username: 'me', url: 'https://shop.example' }] });
  answers.groups = () => ({ root: { id: 'root', name: 'Root', children: [] } });
  answers.add_login_url = () => ({ kind: 'updated', entry_id: 'k1' });
  answers.save_login = () => ({ kind: 'created', entry_id: 'n1' });
  const run = async (id, act) => {
    session.data.pending = [{ id, tab: 9, url: 'https://example.com/login', username: 'me', password: 'pw',
      created: Date.now(), card: true }];
    const popup = connect('popup', POPUP);
    popup.send({ type: 'pending', id });
    await tick();
    assert.equal(popup.out.find((m) => m.type === 'view').check.kind, 'elsewhere');
    requests.length = 0;
    popup.send({ type: 'act', id, ...act });
    await tick();
    return requests.filter((r) => r.type === 'save_login' || r.type === 'add_login_url');
  };
  const [add, ...more] = await run('e1', { action: 'save', choice: 'k1' });
  assert.deepEqual([add.type, add.entry_id, add.password, more.length], ['add_login_url', 'k1', 'pw', 0]);
  const [save] = await run('e2', { action: 'save_new', choice: 'root' });
  assert.deepEqual([save.type, save.entry_id, save.group_id], ['save_login', undefined, 'root']);
  for (const k of ['check_login', 'groups', 'add_login_url', 'save_login']) delete answers[k];
});

test('popup forget drops only that pending login and closes its card', async () => {
  const login = (id) => ({ id, tab: 9, url: 'https://example.com/login', username: id, password: 'pw', created: Date.now(), card: true });
  session.data.pending = [login('f1'), login('f2')];
  tabMessages.length = 0;
  requests.length = 0;
  connect('popup', POPUP).send({ type: 'forget', id: 'f1' });
  await tick();
  assert.deepEqual(session.data.pending.map((p) => p.id), ['f2']);
  assert.deepEqual(closes().map(([, m]) => m.token), ['f1']);
  assert.equal(requests.length, 0);
});
