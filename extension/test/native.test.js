import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHmac } from 'node:crypto';
import { OxkeyClient, OxkeyError } from '../src/native.js';

const b64 = (b) => Buffer.from(b).toString('base64');
const SECRET = Buffer.alloc(32, 7);
const NONCE = Buffer.alloc(32, 9);

function memStorage(init = {}) {
  const d = { ...init };
  return {
    d,
    async get(k) { return k in d ? { [k]: d[k] } : {}; },
    async set(o) { Object.assign(d, o); },
    async remove(k) { delete d[k]; },
  };
}

// Fake native host + app. `silent`: never answers.
function fakeApp({ silent = false, secret = SECRET } = {}) {
  const app = { sent: [], ports: [], silent };
  app.connect = () => {
    let msg, dis;
    const port = {
      postMessage(m) {
        app.sent.push(m);
        if (app.silent) return;
        queueMicrotask(() => {
          const ok = (result) => msg({ id: m.id, ok: true, result });
          const err = (error) => msg({ id: m.id, ok: false, error });
          if (m.type === 'hello') ok({ nonce: b64(NONCE) });
          else if (m.type === 'auth') {
            const mac = createHmac('sha256', secret).update(NONCE).digest('base64');
            m.pairing_id === 'p1' && m.mac === mac ? ok({ state: 'unlocked', database: 'a.kdbx' }) : err('unpaired');
          } else if (m.type === 'pair') ok({ pairing_id: 'p1', secret: b64(SECRET) });
          else if (m.type === 'status') ok({ state: 'unlocked', database: 'a.kdbx' });
          else if (m.type === 'entries_for_url') ok({ entries: [] });
          else err('invalid');
        });
      },
      onMessage: { addListener: (f) => (msg = f) },
      onDisconnect: { addListener: (f) => (dis = f) },
      disconnect() { dis?.(); },
    };
    port.emit = (m) => msg(m);
    port.drop = () => dis();
    app.ports.push(port);
    return port;
  };
  return app;
}
const paired = () => memStorage({ pairing: { pairing_id: 'p1', secret: b64(SECRET) } });
const types = (app) => app.sent.map((m) => m.type);

test('authenticates once per connection', async () => {
  const app = fakeApp();
  const c = new OxkeyClient({ connect: app.connect, storage: paired() });
  await c.request('entries_for_url', { url: 'https://a.com' });
  await c.request('entries_for_url', { url: 'https://a.com' });
  assert.deepEqual(types(app), ['hello', 'auth', 'entries_for_url', 'entries_for_url']);
  const expected = createHmac('sha256', SECRET).update(NONCE).digest('base64');
  assert.equal(app.sent[1].mac, expected);
  assert.equal(app.sent[1].pairing_id, 'p1');
  assert.equal(c.status.state, 'unlocked');
});

test('unpaired deletes the stored pairing', async () => {
  const app = fakeApp({ secret: Buffer.alloc(32, 1) });
  const storage = paired();
  const c = new OxkeyClient({ connect: app.connect, storage });
  await assert.rejects(c.request('status'), (e) => e instanceof OxkeyError && e.code === 'unpaired');
  assert.equal('pairing' in storage.d, false);
  assert.deepEqual(types(app), ['hello', 'auth']);
});

test('pair emits the code and stores pairing_id and secret', async () => {
  const app = fakeApp();
  const storage = memStorage();
  const c = new OxkeyClient({ connect: app.connect, storage });
  let code;
  c.addEventListener('paircode', (e) => (code = e.detail));
  const p = c.pair();
  assert.match(code, /^\d{6}$/);
  await p;
  const pair = app.sent.find((m) => m.type === 'pair');
  assert.equal(pair.code, code);
  assert.deepEqual(storage.d.pairing, { pairing_id: 'p1', secret: b64(SECRET) });
});

test('request without a pairing fails as unpaired and sends nothing', async () => {
  const app = fakeApp();
  const c = new OxkeyClient({ connect: app.connect, storage: memStorage() });
  await assert.rejects(c.request('status'), { code: 'unpaired' });
  assert.equal(app.sent.some((m) => m.type === 'status'), false);
});

test('disconnect rejects pending requests', async () => {
  const app = fakeApp();
  const c = new OxkeyClient({ connect: app.connect, storage: paired() });
  await c.request('status').catch(() => {});
  app.silent = true;
  const p = c.request('entries_for_url', { url: 'https://a.com' });
  await new Promise((r) => setTimeout(r, 5));
  app.ports[0].drop();
  await assert.rejects(p, { code: 'disconnected' });
  assert.equal(c.status.state, 'offline');
});

test('id-less error frame fails all pending requests', async () => {
  const app = fakeApp({ silent: true });
  const c = new OxkeyClient({ connect: app.connect, storage: paired() });
  const p = c.request('status');
  await new Promise((r) => setTimeout(r, 5));
  app.ports[0].emit({ ok: false, error: 'app_unavailable' });
  await assert.rejects(p, { code: 'app_unavailable' });
});

test('locked status event clears entries', async () => {
  const app = fakeApp();
  const c = new OxkeyClient({ connect: app.connect, storage: paired() });
  await c.request('status');
  let seen;
  c.addEventListener('status', () => (seen = c.status));
  app.ports[0].emit({ event: 'status', state: 'locked', database: null });
  assert.equal(seen.state, 'locked');
  assert.equal(c.status.state, 'locked');
});

test('times out', async () => {
  const app = fakeApp({ silent: true });
  const c = new OxkeyClient({ connect: app.connect, storage: paired(), timeoutMs: 10 });
  await assert.rejects(c.request('status'), { code: 'timeout' });
});
