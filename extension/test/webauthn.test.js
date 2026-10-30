// The page-world hook (webauthn-main.js) in jsdom with a stubbed WebAuthn and a fake relay.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { load } from './load.js';

const b64 = (s) => Buffer.from(s).toString('base64');

// `answer(request)` is the relay's reply (the background's answer) or null.
function page({ answer, activation = true }) {
  const requests = [];
  const window = load('hidden.html', ['webauthn-main.js'], (w) => {
    w.PublicKeyCredential = class {};
    w.AuthenticatorAssertionResponse = class {};
    w.TextEncoder = TextEncoder;
    Object.defineProperty(w, 'crypto', { value: globalThis.crypto });
    Object.defineProperty(w.navigator, 'userActivation', { value: { isActive: activation } });
    Object.defineProperty(w.navigator, 'credentials', { value: { get: async () => 'browser' } });
    // jsdom's postMessage sets no source
    w.postMessage = (data) => setTimeout(() => w.dispatchEvent(new w.MessageEvent('message', { data, source: w })), 0);
    w.addEventListener('message', (e) => {
      if (e.data?.oxkey !== 'webauthn-get') return;
      requests.push(e.data);
      w.postMessage({ oxkey: 'webauthn-result', id: e.data.id, result: answer(e.data) });
    });
  });
  return { window, requests };
}

const options = { publicKey: { challenge: new Uint8Array([1, 2, 3]).buffer, rpId: 'example.com', allowCredentials: [{ id: new Uint8Array([9]).buffer }] } };

test('a passkey answer becomes the credential the page asked for', async () => {
  const { window, requests } = page({
    answer: () => ({ credential_id: 'Ab-_', user_handle: 'dXNlcg', authenticator_data: b64('data'), signature: b64('sig') }),
  });
  const credential = await window.navigator.credentials.get(options);
  assert.equal(requests.length, 1);
  assert.equal(requests[0].rpId, 'example.com');
  assert.deepEqual(requests[0].allow, ['CQ']);
  const hash = Buffer.from(await globalThis.crypto.subtle.digest('SHA-256', credential.response.clientDataJSON));
  assert.equal(requests[0].clientDataHash, hash.toString('base64'));
  const client = JSON.parse(Buffer.from(credential.response.clientDataJSON).toString());
  assert.deepEqual(client, { type: 'webauthn.get', challenge: 'AQID', origin: 'https://example.com', crossOrigin: false });
  assert.equal(credential.id, 'Ab-_');
  assert.deepEqual([...new Uint8Array(credential.rawId)], [1, 191, 191]);
  assert.equal(Buffer.from(credential.response.signature).toString(), 'sig');
  assert.equal(Buffer.from(credential.response.userHandle).toString(), 'user');
  assert.equal(credential.type, 'public-key');
});

test('no passkey, or a request the hook does not handle, goes to the browser', async () => {
  const none = page({ answer: () => null });
  assert.equal(await none.window.navigator.credentials.get(options), 'browser');
  assert.equal(none.requests.length, 1);

  const untouched = page({ answer: () => assert.fail('asked') });
  assert.equal(await untouched.window.navigator.credentials.get({ password: true }), 'browser');
  assert.equal(await untouched.window.navigator.credentials.get({ ...options, mediation: 'conditional' }), 'browser');
  assert.equal(untouched.requests.length, 0);

  const idle = page({ answer: () => assert.fail('asked'), activation: false });
  assert.equal(await idle.window.navigator.credentials.get(options), 'browser');
  assert.equal(idle.requests.length, 0);
});
