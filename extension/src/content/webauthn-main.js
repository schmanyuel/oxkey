// Runs in the page's own world: answers navigator.credentials.get() with an Oxkey passkey when
// the app has one for the site and create() with a new one, otherwise calls the browser's original. Nothing secret passes
// here: the request and the finished assertion are what the page gets anyway. The signing key
// never leaves the app. The relay (webauthn-relay.js) forwards to the background.
(() => {
  const credentials = navigator.credentials;
  if (!credentials || !globalThis.PublicKeyCredential) return;
  const original = credentials.get.bind(credentials);
  const TIMEOUT_MS = 125000; // the app waits up to 120 s for Touch ID
  let nextId = 0;

  const bytes = (v) => (ArrayBuffer.isView(v) ? new Uint8Array(v.buffer, v.byteOffset, v.byteLength) : new Uint8Array(v));
  const b64 = (v) => btoa(String.fromCharCode(...bytes(v)));
  const toUrl = (s) => s.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
  const b64url = (v) => toUrl(b64(v));
  const fromB64 = (s) => Uint8Array.from(atob(s.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0)).buffer;

  // The browser's response classes have getter-only properties on their prototypes, so plain
  // assignment (Object.assign) throws: define own properties instead.
  const own = (target, props) => {
    for (const [key, value] of Object.entries(props)) {
      Object.defineProperty(target, key, { value, enumerable: true, configurable: true });
    }
    return target;
  };

  // What the browser gives a page when the user says no.
  const cancelled = () => new DOMException('The operation was cancelled.', 'NotAllowedError');

  // The relay answers with null for "not here": the original takes over.
  function ask(oxkey, request) {
    const id = ++nextId;
    return new Promise((resolve) => {
      const done = (result) => { clearTimeout(timer); removeEventListener('message', onMessage); resolve(result); };
      const onMessage = (e) => {
        if (e.source === window && e.data?.oxkey === 'webauthn-result' && e.data.id === id) done(e.data.result ?? null);
      };
      const timer = setTimeout(() => done(null), TIMEOUT_MS);
      addEventListener('message', onMessage);
      postMessage({ oxkey, id, ...request }, location.origin);
    });
  }

  function credential(result, clientDataJSON) {
    const response = Object.create(AuthenticatorAssertionResponse.prototype);
    own(response, {
      clientDataJSON,
      authenticatorData: fromB64(result.authenticator_data),
      signature: fromB64(result.signature),
      userHandle: result.user_handle ? fromB64(result.user_handle) : null,
    });
    const id = result.credential_id;
    const out = Object.create(PublicKeyCredential.prototype);
    own(out, {
      id, rawId: fromB64(id), response, type: 'public-key', authenticatorAttachment: 'platform',
      getClientExtensionResults: () => ({}),
      toJSON: () => ({
        id, rawId: id, type: 'public-key', authenticatorAttachment: 'platform', clientExtensionResults: {},
        response: {
          clientDataJSON: b64url(clientDataJSON),
          authenticatorData: toUrl(result.authenticator_data),
          signature: toUrl(result.signature),
          userHandle: result.user_handle || undefined,
        },
      }),
    });
    return out;
  }

  // Only a request in the top frame of a page the user has interacted with (hasBeenActive, not the
  // 5 s isActive: sites fetch the challenge first, and the click is stale by then); autofill-style
  // (conditional) requests, iframes and aborted requests stay with the browser.
  const handled = (options) => options?.publicKey && options.mediation !== 'conditional'
    && window.top === window && !options.signal?.aborted && navigator.userActivation?.hasBeenActive;

  async function clientData(type, pk) {
    const json = new TextEncoder().encode(JSON.stringify({
      type, challenge: b64url(pk.challenge), origin: location.origin, crossOrigin: false,
    })).buffer;
    return { json, hash: b64(await crypto.subtle.digest('SHA-256', json)) };
  }

  credentials.get = async function get(options) {
    if (!handled(options)) return original(options);
    const pk = options.publicKey;
    const data = await clientData('webauthn.get', pk);
    const result = await ask('webauthn-get', {
      rpId: pk.rpId ?? location.hostname,
      allow: (pk.allowCredentials ?? []).map((c) => b64url(c.id)),
      clientDataHash: data.hash,
    });
    if (result?.cancelled) throw cancelled();
    return result ? credential(result, data.json) : original(options);
  };

  function created(result, clientDataJSON) {
    const id = result.credential_id;
    const response = Object.create(AuthenticatorAttestationResponse.prototype);
    own(response, {
      clientDataJSON,
      attestationObject: fromB64(result.attestation_object),
      getTransports: () => ['internal'],
      getAuthenticatorData: () => fromB64(result.authenticator_data),
      getPublicKey: () => fromB64(result.public_key),
      getPublicKeyAlgorithm: () => -7,
    });
    const out = Object.create(PublicKeyCredential.prototype);
    own(out, {
      id, rawId: fromB64(id), response, type: 'public-key', authenticatorAttachment: 'platform',
      getClientExtensionResults: () => ({}),
      toJSON: () => ({
        id, rawId: id, type: 'public-key', authenticatorAttachment: 'platform', clientExtensionResults: {},
        response: {
          clientDataJSON: b64url(clientDataJSON),
          attestationObject: toUrl(result.attestation_object),
          authenticatorData: toUrl(result.authenticator_data),
          publicKey: toUrl(result.public_key),
          publicKeyAlgorithm: -7,
          transports: ['internal'],
        },
      }),
    });
    return out;
  }

  const originalCreate = credentials.create.bind(credentials);
  // ES256 only: a site that does not accept it gets the browser.
  credentials.create = async function create(options) {
    const pk = options?.publicKey;
    if (!handled(options) || !globalThis.AuthenticatorAttestationResponse
        || !(pk.pubKeyCredParams ?? []).some((p) => p.alg === -7)) {
      return originalCreate(options);
    }
    const data = await clientData('webauthn.create', pk);
    const result = await ask('webauthn-create', {
      rpId: pk.rp?.id ?? location.hostname,
      rpName: pk.rp?.name,
      userName: pk.user?.name,
      userHandle: pk.user?.id ? b64url(pk.user.id) : '',
      exclude: (pk.excludeCredentials ?? []).map((c) => b64url(c.id)),
    });
    if (result?.cancelled) throw cancelled();
    if (result?.excluded) throw new DOMException('A passkey for this account already exists.', 'InvalidStateError');
    return result ? created(result, data.json) : originalCreate(options);
  };
})();
