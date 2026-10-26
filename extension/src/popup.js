const api = globalThis.browser ?? globalThis.chrome;
const $ = (id) => document.getElementById(id);
const ask = (type) => api.runtime.sendMessage({ to: 'oxkey', type });

const TEXT = {
  locked: 'Oxkey is locked',
  offline: 'Oxkey is not running',
  unpaired: 'Not paired',
};

async function refresh() {
  const r = await ask('status');
  if (!r?.ok) { $('status').textContent = 'Error: ' + (r?.error ?? 'no answer'); return; }
  const { state, database, pairing } = r.result;
  $('status').textContent = state === 'unlocked' ? `Oxkey (Mac) · ${database}` : TEXT[state] ?? state;
  $('code').hidden = !(pairing?.code && !pairing.done && !pairing.error);
  $('code').textContent = `Pairing code: ${pairing?.code}`;
  if (pairing?.error) $('status').textContent = `Pairing failed: ${pairing.error}`;
  $('pair').hidden = state !== 'unpaired';
  // Keep polling while a pairing is waiting for the Mac app.
  if (pairing && !pairing.done && !pairing.error) setTimeout(refresh, 1000);
}

$('pair').addEventListener('click', async () => {
  $('pair').hidden = true;
  await ask('pair');
  refresh();
});

refresh();

// Browsers assign the manifest's shortcuts only on first install and skip taken ones.
async function checkShortcuts() {
  const commands = await api.commands.getAll();
  $('keys').hidden = !commands.some((c) => !c.shortcut);
}

$('setkeys').addEventListener('click', () => {
  if (api.commands.openShortcutSettings) api.commands.openShortcutSettings(); // Firefox
  else api.tabs.create({ url: 'chrome://extensions/shortcuts' });
  window.close();
});

checkShortcuts();
