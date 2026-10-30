// Which account signs in, when a site has several passkeys. Runs in a small extension window
// the background opened; the token in the URL ties it to the page's request. Closing the window
// cancels.
import { api, applyAccent, navigate, renderRows, selected, select } from './common.js';

const $ = (id) => document.getElementById(id);
const list = $('list');
const port = api.runtime.connect({ name: 'passkey' });

function choose(li) {
  if (li) port.postMessage({ type: 'choose', entry_id: li.dataset.id });
}

port.onMessage.addListener((m) => {
  if (m.type !== 'view') return;
  $('site').textContent = m.site;
  renderRows(list, m.options);
  list.focus();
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
  choose(li);
});

applyAccent();
port.postMessage({ type: 'hello', token: location.hash.slice(1) });
