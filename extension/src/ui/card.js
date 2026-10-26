// Save card at the top right of the page after a submit. Runs as an extension page in an iframe;
// the background knows which pending login the token belongs to and does every request.
import { api, applyAccent } from './common.js';

const $ = (id) => document.getElementById(id);
const port = api.runtime.connect({ name: 'card' });
let view = null;

const QUESTIONS = {
  new: (site) => [`Save login for ${site}?`, 'Save'],
  changed: () => ['Update password?', 'Update'],
  replaces_existing: (site) => [`Update the existing entry for ${site}?`, 'Update'],
};

const ERRORS = {
  locked: 'Oxkey is locked. Unlock it on your Mac, then press Enter again.',
  offline: 'Oxkey is not running. Start it, then press Enter again.',
  unpaired: 'Oxkey is not paired. Pair it from the Oxkey toolbar button.',
  error: 'Could not save. Press Enter to try again.',
};

// Group tree as select options, children indented under their parent.
const groupOptions = (group, depth = 0) => [
  [group.id, '  '.repeat(depth) + group.name],
  ...group.children.flatMap((child) => groupOptions(child, depth + 1)),
];

function render(first) {
  const { kind, candidates = [], groups } = view.check;
  const [question, primary] = QUESTIONS[kind](view.site);
  $('site').textContent = view.site;
  $('question').textContent = question;
  $('primary-label').textContent = primary;
  $('user').textContent = view.username || '(no username)';
  $('pick-label').textContent = kind === 'new' ? 'Group' : 'Entry';
  const options = kind === 'new' ? groupOptions(groups)
    : candidates.map((c) => [c.id, c.username ? `${c.title} · ${c.username}` : c.title]);
  const keep = $('choice').value;
  $('choice').replaceChildren(...options.map(([id, label]) => new Option(label, id)));
  if (keep) $('choice').value = keep;
  $('keep').hidden = kind !== 'replaces_existing';
  $('error').hidden = !view.error;
  $('error').textContent = ERRORS[view.error] ?? '';
  if (first) $('primary').focus();
  port.postMessage({ type: 'resize', height: document.documentElement.scrollHeight });
}

// Keyboard activation (detail 0) acts at once; pointer clicks are checked against the page first.
function act(action, e) {
  const point = e?.detail > 0 ? { x: e.clientX, y: e.clientY } : undefined;
  port.postMessage({ type: 'act', action, choice: $('choice').value, point });
}

for (const [id, action] of [['primary', 'save'], ['keep', 'keep'], ['never', 'never'], ['later', 'later']]) {
  $(id).addEventListener('click', (e) => { if (e.isTrusted) act(action, e); });
}

document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') { e.preventDefault(); act('later'); }
  // On a button Enter clicks that button; everywhere else it saves.
  if (e.key === 'Enter' && e.target.tagName !== 'BUTTON') { e.preventDefault(); act('save'); }
});

port.onMessage.addListener((m) => {
  if (m.type !== 'view') return;
  const first = !view;
  view = m;
  render(first);
});

applyAccent();
port.postMessage({ type: 'hello', token: location.hash.slice(1) });
