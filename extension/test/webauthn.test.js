// The page-world hook (webauthn-main.js) in jsdom with a stubbed WebAuthn and a fake relay.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { load } from './load.js';

const b64 = (s) => Buffer.from(s).toString('base64');

// `answer(request)` is the relay's reply (the background's answer) or null.
function page({ answer, activation = true }) {
  const requests = [];
  const window = load('hidden.html', ['webauthn-main.js'], (w) => {
    // like the browser's: the properties are getter-only on the prototype, assignment throws
    const getterOnly = (names) => {
      const cls = class {};
      for (const name of names) Object.defineProperty(cls.prototype, name, { get() { throw new TypeError('Illegal invocation'); } });
      return cls;
    };
    w.PublicKeyCredential = getterOnly(['id', 'rawId', 'type', 'response', 'authenticatorAttachment']);
    w.AuthenticatorAssertionResponse = getterOnly(['clientDataJSON', 'authenticatorData', 'signature', 'userHandle']);
    w.TextEncoder = TextEncoder;
    Object.defineProperty(w, 'crypto', { value: globalThis.crypto });
    Object.defineProperty(w.navigator, 'userActivation', { value: { hasBeenActive: activation } });
    w.AuthenticatorAttestationResponse = getterOnly(['clientDataJSON', 'attestationObject']);
    Object.defineProperty(w.navigator, 'credentials', {
      value: { get: async () => 'browser', create: async () => 'browser' },
    });
    // jsdom's postMessage sets no source
    w.postMessage = (data) => setTimeout(() => w.dispatchEvent(new w.MessageEvent('message', { data, source: w })), 0);
    w.addEventListener('message', (e) => {
      if (!['webauthn-get', 'webauthn-create'].includes(e.data?.oxkey)) return;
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

const creation = {
  publicKey: {
    challenge: new Uint8Array([1, 2, 3]).buffer,
    rp: { id: 'example.com', name: 'Example' },
    user: { id: new Uint8Array([117, 115, 101, 114]).buffer, name: 'me@example.com', displayName: 'Me' },
    pubKeyCredParams: [{ type: 'public-key', alg: -8 }, { type: 'public-key', alg: -7 }],
    excludeCredentials: [{ id: new Uint8Array([9]).buffer }],
  },
};

test('a created passkey becomes the registration the page asked for', async () => {
  const { window, requests } = page({
    answer: () => ({
      credential_id: 'Ab-_', authenticator_data: b64('data'), public_key: b64('key'), attestation_object: b64('att'),
    }),
  });
  const credential = await window.navigator.credentials.create(creation);
  assert.equal(requests[0].oxkey, 'webauthn-create');
  assert.deepEqual({ ...requests[0], id: 0 }, {
    oxkey: 'webauthn-create', id: 0, rpId: 'example.com', rpName: 'Example', userName: 'me@example.com',
    userHandle: 'dXNlcg', exclude: ['CQ'],
  });
  const client = JSON.parse(Buffer.from(credential.response.clientDataJSON).toString());
  assert.deepEqual(client, { type: 'webauthn.create', challenge: 'AQID', origin: 'https://example.com', crossOrigin: false });
  assert.equal(credential.id, 'Ab-_');
  assert.equal(Buffer.from(credential.response.attestationObject).toString(), 'att');
  assert.equal(Buffer.from(credential.response.getPublicKey()).toString(), 'key');
  assert.equal(credential.response.getPublicKeyAlgorithm(), -7);
  assert.deepEqual(Array.from(credential.response.getTransports()), ['internal']);
});

test('create: an excluded credential is an InvalidStateError, a site without ES256 gets the browser', async () => {
  const taken = page({ answer: () => ({ excluded: true }) });
  await assert.rejects(taken.window.navigator.credentials.create(creation), { name: 'InvalidStateError' });

  const none = page({ answer: () => null });
  assert.equal(await none.window.navigator.credentials.create(creation), 'browser');

  const rsa = page({ answer: () => assert.fail('asked') });
  const onlyRsa = { publicKey: { ...creation.publicKey, pubKeyCredParams: [{ type: 'public-key', alg: -257 }] } };
  assert.equal(await rsa.window.navigator.credentials.create(onlyRsa), 'browser');
  assert.equal(rsa.requests.length, 0);
});

test('a cancelled sign-in or registration is NotAllowedError, not the browser dialog', async () => {
  const { window } = page({ answer: () => ({ cancelled: true }) });
  await assert.rejects(window.navigator.credentials.get(options), { name: 'NotAllowedError' });
  await assert.rejects(window.navigator.credentials.create(creation), { name: 'NotAllowedError' });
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
