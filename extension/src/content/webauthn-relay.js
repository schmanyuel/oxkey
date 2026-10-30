// Forwards the page-world hook's WebAuthn requests (webauthn-main.js) to the background and
// returns the answer. Which site asks comes from the browser (the sender), not from the page.
const api = globalThis.browser ?? globalThis.chrome;

addEventListener('message', (e) => {
  const m = e.data;
  if (e.source !== window || m?.oxkey !== 'webauthn-get') return;
  const reply = (result) => postMessage({ oxkey: 'webauthn-result', id: m.id, result }, location.origin);
  api.runtime
    .sendMessage({ type: 'webauthn-get', rpId: m.rpId, allow: m.allow, clientDataHash: m.clientDataHash })
    .then((r) => reply(r ?? null), () => reply(null));
});
