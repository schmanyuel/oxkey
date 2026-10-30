// Client for the Oxkey native-messaging host. Never sends a vault request before
// hello + auth succeeded on the current connection.

export class OxkeyError extends Error {
  constructor(code) {
    super(code);
    this.name = 'OxkeyError';
    this.code = code;
  }
}

const LONG_MS = 120000; // pair/unlock wait for a human

const toB64 = (buf) => btoa(String.fromCharCode(...new Uint8Array(buf)));
const fromB64 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

// Uniform 6 digits: reject the biased tail of the 32-bit range.
export function pairingCode() {
  const limit = Math.floor(2 ** 32 / 1e6) * 1e6;
  const a = new Uint32Array(1);
  do crypto.getRandomValues(a); while (a[0] >= limit);
  return String(a[0] % 1e6).padStart(6, '0');
}

export class OxkeyClient extends EventTarget {
  #connect; #storage; #timeoutMs;
  #conn = null; // {port, pending: Map, authed: Promise|null}
  #nextId = 1;
  #status = { state: 'unknown', database: null };

  constructor({ connect, storage, timeoutMs = 15000 }) {
    super();
    this.#connect = connect;
    this.#storage = storage;
    this.#timeoutMs = timeoutMs;
  }

  get status() { return { ...this.#status }; }

  #setStatus(state, database = null) {
    this.#status = { state, database };
    this.dispatchEvent(new Event('status'));
  }

  #open() {
    if (this.#conn) return this.#conn;
    const port = this.#connect();
    const conn = { port, pending: new Map(), authed: null };
    this.#conn = conn;
    port.onMessage.addListener((m) => this.#onMessage(conn, m));
    port.onDisconnect.addListener(() => this.#onDisconnect(conn));
    return conn;
  }

  #failAll(conn, code) {
    const pending = [...conn.pending.values()];
    conn.pending.clear();
    for (const p of pending) p.reject(new OxkeyError(code));
  }

  #onDisconnect(conn) {
    if (this.#conn === conn) this.#conn = null;
    this.#failAll(conn, 'disconnected');
    this.#setStatus('offline');
  }

  #onMessage(conn, m) {
    if (m.event === 'status') {
      if (this.#conn === conn) this.#setStatus(m.state, m.database ?? null);
    } else if (m.id === undefined) {
      if (m.ok === false) this.#failAll(conn, m.error); // e.g. app_unavailable from the host
    } else {
      const p = conn.pending.get(m.id);
      if (!p) return;
      conn.pending.delete(m.id);
      m.ok ? p.resolve(m.result) : p.reject(new OxkeyError(m.error));
    }
  }

  #send(conn, type, fields, timeoutMs) {
    return new Promise((resolve, reject) => {
      const id = this.#nextId++;
      const timer = setTimeout(() => {
        conn.pending.delete(id);
        reject(new OxkeyError('timeout'));
      }, timeoutMs);
      conn.pending.set(id, {
        resolve: (r) => { clearTimeout(timer); resolve(r); },
        reject: (e) => { clearTimeout(timer); reject(e); },
      });
      try {
        conn.port.postMessage({ id, type, ...fields });
      } catch {
        clearTimeout(timer);
        conn.pending.delete(id);
        reject(new OxkeyError('disconnected'));
      }
    });
  }

  async #authenticate(conn, pairing) {
    const { nonce } = await this.#send(conn, 'hello', {}, this.#timeoutMs);
    const key = await crypto.subtle.importKey('raw', fromB64(pairing.secret),
      { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
    const mac = toB64(await crypto.subtle.sign('HMAC', key, fromB64(nonce)));
    try {
      const r = await this.#send(conn, 'auth', { pairing_id: pairing.pairing_id, mac }, this.#timeoutMs);
      this.#setStatus(r.state, r.database ?? null);
    } catch (e) {
      if (e.code === 'unpaired') await this.#storage.remove('pairing');
      throw e;
    }
  }

  async #ready(reuse) {
    const { pairing } = await this.#storage.get('pairing');
    if (!pairing) throw new OxkeyError('unpaired');
    if (reuse && !this.#conn) throw new OxkeyError('disconnected');
    const conn = this.#open();
    conn.authed ??= this.#authenticate(conn, pairing).catch((e) => {
      conn.authed = null;
      throw e;
    });
    await conn.authed;
    return conn;
  }

  // `reuse`: only over the open connection, never start one (no user action behind it).
  async request(type, fields = {}, { timeoutMs, reuse = false } = {}) {
    const conn = await this.#ready(reuse);
    const t = timeoutMs ?? (['unlock', 'passkey_assert', 'passkey_create'].includes(type) ? LONG_MS : this.#timeoutMs);
    return this.#send(conn, type, fields, t);
  }

  async pair() {
    const conn = this.#open();
    const code = pairingCode();
    this.dispatchEvent(new CustomEvent('paircode', { detail: code }));
    const { pairing_id, secret } = await this.#send(conn, 'pair', { code }, LONG_MS);
    await this.#storage.set({ pairing: { pairing_id, secret } });
    await this.#ready(); // authenticate so the status is known
  }
}
