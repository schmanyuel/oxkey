// The dropdown under a page field. Runs as an extension page in an iframe, so the page can
// neither read nor restyle it. Talks to the background over one port; the background knows
// which tab, frame and URL the token belongs to.
import { api, applyAccent, contentHeight, navigate, renderRows, selected, select } from './common.js';

const $ = (id) => document.getElementById(id);
const list = $('list');
const port = api.runtime.connect({ name: 'dropdown' });
let view = null;

const STATES = {
  loading: ['Connecting to Oxkey…', ''],
  locked: ['Oxkey is locked', 'Unlock it on your Mac to continue.'],
  offline: ['Oxkey is not running', 'Start Oxkey on your Mac.'],
  unpaired: ['Oxkey is not paired', 'Pair it from the Oxkey toolbar button.'],
  error: ['Something went wrong', 'Close and try again.'],
};

function render() {
  const otp = view.kind === 'otp';
  const gen = view.kind === 'new-password';
  $('site').textContent = view.site;
  $('http').hidden = !view.http;
  $('fill-hint').textContent = gen ? 'fill and save' : 'fill';
  $('reroll-hint').hidden = !gen;
  $('open-hint').hidden = gen;
  list.setAttribute('aria-label', otp ? `One-time codes for ${view.site}`
    : gen ? `Generate a password for ${view.site}` : `Logins for ${view.site}`);
  renderRows(list, view.entries.map((e) => ({
    id: e.id, title: e.title, icon: e.icon, sub: e.preview ?? e.username, mono: e.preview !== undefined, plain: gen,
    ...(otp && e.totp ? { code: e.totp.code, remaining: e.totp.remaining, period: e.totp.period } : {}),
  })));
  let message = STATES[view.state];
  if (view.state === 'ready' && !view.entries.length) {
    message = [otp ? `No one-time codes for ${view.site}` : `No logins for ${view.site}`, ''];
  }
  $('state').hidden = !message;
  list.hidden = !!message;
  if (message) {
    const box = $('state');
    if (box.dataset.state !== view.state) { // swap, not the per-second re-render
      box.dataset.state = view.state;
      box.style.animation = 'none'; // restart the fade (reflow in between)
      void box.offsetWidth;
      box.style.animation = '';
    }
    $('state').querySelector('b').textContent = message[0];
    $('state').querySelector('span').textContent = message[1];
  }
  port.postMessage({ type: 'resize', height: contentHeight() });
}

function fill(li, point) {
  if (li) port.postMessage({ type: 'fill', entry_id: li.dataset.id, ...(point ? { point } : {}) });
}

port.onMessage.addListener((m) => {
  if (m.type !== 'view') return;
  view = m;
  render();
});

document.addEventListener('keydown', (e) => {
  if (navigate(list, e)) return;
  if (e.key === 'Enter') { e.preventDefault(); fill(selected(list)); }
  // ⌘E (Ctrl+E elsewhere) shows the selected login in the Oxkey app.
  if (e.key.toLowerCase() === 'e' && (e.metaKey || e.ctrlKey) && !e.altKey && view?.kind !== 'new-password') {
    e.preventDefault();
    const li = selected(list);
    if (li) port.postMessage({ type: 'open', entry_id: li.dataset.id });
  }
  if (e.key.toLowerCase() === 'r' && view?.kind === 'new-password' && !e.metaKey && !e.ctrlKey && !e.altKey) {
    e.preventDefault();
    port.postMessage({ type: 'reload' }); // new previews
  }
  if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); port.postMessage({ type: 'close' }); }
});

// Pointer input counts only when the browser made it; the background then asks the page's
// content script whether the dropdown is really the visible thing at that point.
list.addEventListener('click', (e) => {
  const li = e.target.closest('.ox-row');
  if (!e.isTrusted || !li) return;
  select(list, li);
  fill(li, { x: e.clientX, y: e.clientY });
});

// Codes count down here and are fetched again when one runs out.
setInterval(() => {
  if (view?.kind !== 'otp' || view.state !== 'ready') return;
  let expired = false;
  for (const e of view.entries) {
    if (!e.totp) continue;
    e.totp.remaining -= 1;
    if (e.totp.remaining <= 0) expired = true;
  }
  if (expired) port.postMessage({ type: 'reload' });
  else render();
}, 1000);

applyAccent();
port.postMessage({ type: 'hello', token: location.hash.slice(1) });
list.focus();
