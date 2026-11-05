// Which account signs in, when a site has several passkeys. Runs as an extension page in an
// iframe in the page (the save card's slot); the token in the URL ties it to the page's request.
// Removing the card cancels.
import { api, applyAccent, contentHeight, navigate, renderRows, selected, select } from './common.js';

const $ = (id) => document.getElementById(id);
const list = $('list');
const port = api.runtime.connect({ name: 'passkey' });

// Keyboard activation acts at once; pointer clicks are checked against the page first.
function choose(li, point) {
  if (li) port.postMessage({ type: 'choose', entry_id: li.dataset.id, ...(point ? { point } : {}) });
}

port.onMessage.addListener((m) => {
  if (m.type !== 'view') return;
  $('site').textContent = m.site;
  if (m.saved) {
    // Confirmation after a registration: no question, closes by itself (cancel = close the card).
    $('menu').hidden = true;
    $('saved').hidden = false;
    $('live').textContent = 'Passkey saved to Oxkey';
    port.postMessage({ type: 'resize', height: contentHeight() });
    setTimeout(() => port.postMessage({ type: 'cancel' }), 1800);
    return;
  }
  renderRows(list, m.options);
  list.focus();
  port.postMessage({ type: 'resize', height: contentHeight() });
});

document.addEventListener('keydown', (e) => {
  if (navigate(list, e)) return;
  if (e.key === 'Enter') { e.preventDefault(); choose(selected(list)); }
  if (e.key === 'Escape') { e.preventDefault(); port.postMessage({ type: 'cancel' }); }
});

list.addEventListener('click', (e) => {
  const li = e.target.closest('.ox-row');
  if (!e.isTrusted || !li) return;
  select(list, li);
  choose(li, { x: e.clientX, y: e.clientY });
});

applyAccent();
port.postMessage({ type: 'hello', token: location.hash.slice(1) });
