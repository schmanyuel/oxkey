// Save card at the top right of the page after a submit. Runs as an extension page in an iframe;
// the background knows which pending login the token belongs to and does every request.
import { api, applyAccent, contentHeight, isPicking, renderChoices, setPicking } from './common.js';

const $ = (id) => document.getElementById(id);
const port = api.runtime.connect({ name: 'card' });
let view = null;

const HOLD = 4000; // ms the "Saved" state stays (long enough to reach "Open in Oxkey"); hover or focus pauses it
let holdTimer = null;
let done = false;

function dismiss() {
  clearTimeout(holdTimer);
  port.postMessage({ type: 'dismiss' });
}

function startHold() {
  clearTimeout(holdTimer);
  holdTimer = setTimeout(dismiss, HOLD);
}

function showSaved() {
  done = true;
  document.querySelector('.body').hidden = true;
  $('saved').hidden = false;
  $('live').textContent = 'Saved to Oxkey'; // the region exists empty from the start, so this is announced
  port.postMessage({ type: 'resize', height: contentHeight() });
  // Only the pointer holds it open; the button is for the pointer too (no focus, so Escape/Enter keep their meaning).
  // The pointer is usually still over the card after the click on Save, so the hold always starts.
  document.documentElement.addEventListener('mouseenter', () => clearTimeout(holdTimer));
  document.documentElement.addEventListener('mouseleave', startHold);
  startHold();
}

function render(first) {
  $('site').textContent = view.site;
  renderChoices(view);
  if (first) $('primary').focus();
  port.postMessage({ type: 'resize', height: contentHeight() });
}

// Keyboard activation (detail 0) acts at once; pointer clicks are checked against the page first.
function act(action, e) {
  const point = e?.detail > 0 ? { x: e.clientX, y: e.clientY } : undefined;
  port.postMessage({ type: 'act', action: action === 'save' && isPicking() ? 'save_new' : action, choice: $('choice').value, point });
}

$('open-login').addEventListener('click', (e) => { if (e.isTrusted) port.postMessage({ type: 'open_login', choice: $('choice').value }); });
$('open').addEventListener('click', (e) => { if (e.isTrusted) port.postMessage({ type: 'open' }); });

for (const [id, action] of [['primary', 'save'], ['keep', 'keep'], ['never', 'never'], ['later', 'later']]) {
  $(id).addEventListener('click', (e) => { if (e.isTrusted) act(action, e); });
}

const step = (on) => { setPicking(on); render(true); };
$('create').addEventListener('click', (e) => { if (e.isTrusted) step(true); });
$('back').addEventListener('click', (e) => { if (e.isTrusted) step(false); });

document.addEventListener('keydown', (e) => {
  if (done) { if (e.key === 'Escape') { e.preventDefault(); dismiss(); } return; }
  if (e.key === 'Escape') { e.preventDefault(); if (isPicking()) step(false); else act('later'); }
  // On a button Enter clicks that button; everywhere else it saves.
  if (e.key === 'Enter' && e.target.tagName !== 'BUTTON') { e.preventDefault(); act('save'); }
});

port.onMessage.addListener((m) => {
  if (m.type !== 'view' || done) return;
  if (m.done) { showSaved(); return; }
  const first = !view;
  view = m;
  render(first);
});

applyAccent();
port.postMessage({ type: 'hello', token: location.hash.slice(1) });
