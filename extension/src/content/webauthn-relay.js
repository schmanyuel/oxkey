// Forwards the page-world hook's WebAuthn requests (webauthn-main.js) to the background and
// returns the answer. Which site asks comes from the browser (the sender), not from the page.
const api = globalThis.browser ?? globalThis.chrome;

addEventListener('message', (e) => {
  const { oxkey, id, ...request } = e.data ?? {};
  if (e.source !== window || (oxkey !== 'webauthn-get' && oxkey !== 'webauthn-create')) return;
  const reply = (result) => postMessage({ oxkey: 'webauthn-result', id, result }, location.origin);
  api.runtime.sendMessage({ type: oxkey, ...request }).then((r) => reply(r ?? null), () => reply(null));
});
