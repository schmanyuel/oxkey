// Runs in the page's own world: answers navigator.credentials.get() with an Oxkey passkey when
// the app has one for the site, otherwise calls the browser's original. Nothing secret passes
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

  // The relay answers with null for "not here": the original takes over.
  function ask(request) {
    const id = ++nextId;
    return new Promise((resolve) => {
      const done = (result) => { clearTimeout(timer); removeEventListener('message', onMessage); resolve(result); };
      const onMessage = (e) => {
        if (e.source === window && e.data?.oxkey === 'webauthn-result' && e.data.id === id) done(e.data.result ?? null);
      };
      const timer = setTimeout(() => done(null), TIMEOUT_MS);
      addEventListener('message', onMessage);
      postMessage({ oxkey: 'webauthn-get', id, ...request }, location.origin);
    });
  }

  function credential(result, clientDataJSON) {
    const response = Object.create(AuthenticatorAssertionResponse.prototype);
    Object.assign(response, {
      clientDataJSON,
      authenticatorData: fromB64(result.authenticator_data),
      signature: fromB64(result.signature),
      userHandle: result.user_handle ? fromB64(result.user_handle) : null,
    });
    const id = result.credential_id;
    const out = Object.create(PublicKeyCredential.prototype);
    Object.assign(out, {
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

  credentials.get = async function get(options) {
    const pk = options?.publicKey;
    // Only a user-initiated sign-in in the top frame; autofill-style (conditional) requests,
    // iframes and aborted requests stay with the browser.
    if (!pk || options.mediation === 'conditional' || window.top !== window
        || options.signal?.aborted || !navigator.userActivation?.isActive) {
      return original(options);
    }
    const clientDataJSON = new TextEncoder().encode(JSON.stringify({
      type: 'webauthn.get', challenge: b64url(pk.challenge), origin: location.origin, crossOrigin: false,
    })).buffer;
    const hash = await crypto.subtle.digest('SHA-256', clientDataJSON);
    const result = await ask({
      rpId: pk.rpId ?? location.hostname,
      allow: (pk.allowCredentials ?? []).map((c) => b64url(c.id)),
      clientDataHash: b64(hash),
    });
    return result ? credential(result, clientDataJSON) : original(options);
  };
})();
