// popup.js in jsdom with a fake popup port.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

const tick = () => new Promise((r) => setTimeout(r, 10));
const html = readFileSync(new URL('../src/popup.html', import.meta.url), 'utf8');
const { window } = new JSDOM(html, { url: 'chrome-extension://ext/popup.html', pretendToBeVisual: true });
globalThis.window = window;
globalThis.document = window.document;
globalThis.Option = window.Option;
window.close = () => {}; // the popup closes itself; jsdom would then drop all key events

const sent = [];
let deliver;
globalThis.chrome = {
  runtime: {
    connect: () => ({ postMessage: (m) => sent.push(m), onMessage: { addListener: (l) => { deliver = l; } } }),
    sendMessage: async () => ({ ok: true, result: { state: 'unlocked', database: 'Test.kdbx', pairing: null } }),
  },
  storage: { local: { get: async () => ({}) } },
  commands: { getAll: async () => [] },
};
await import('../src/popup.js');

const $ = (id) => document.getElementById(id);
const rows = () => [...$('list').children].map((li) => li.textContent);
const key = (k, more = {}) => document.dispatchEvent(new window.KeyboardEvent('keydown', { key: k, bubbles: true, ...more }));

test('lists this site, recent and pending; Enter fills, a mismatch asks first, Cmd+B copies', async () => {
  assert.equal(document.activeElement, $('q'));
  assert.deepEqual(sent.at(-1), { type: 'list', query: '' });
  deliver({ type: 'entries', query: '', state: 'ready', site: 'example.com', sections: [
    ['This site', [{ id: 'e1', title: 'Example', username: 'me', url: 'https://example.com' }]],
    ['Recent', [{ id: 'e2', title: 'Other', username: 'you', url: 'https://other.org/x' }]],
  ] });
  deliver({ type: 'pending', logins: [{ id: 'p1', site: 'example.com', username: 'new' }] });
  assert.deepEqual(rows(), ['This site', 'EExampleme', 'Recent', 'OOtheryou', 'Pending logins', 'example.comNot saved yet · new']);

  key('ArrowDown');
  key('Enter');
  assert.deepEqual(sent.at(-1), { type: 'fill', entry_id: 'e2' });
  deliver({ type: 'confirm', entry_id: 'e2', site: 'example.com' });
  assert.equal($('confirm-text').textContent, 'Belongs to other.org, fill on example.com anyway?');
  key('Enter');
  assert.deepEqual(sent.at(-1), { type: 'fill', entry_id: 'e2', confirmed: true });
  assert.ok($('confirm').hidden);

  key('b', { metaKey: true });
  assert.deepEqual(sent.at(-1), { type: 'copy', entry_id: 'e2', field: 'username' });

  key('e', { metaKey: true });
  assert.deepEqual(sent.at(-1), { type: 'open', entry_id: 'e2' });
  $('open').click();
  assert.deepEqual(sent.at(-1), { type: 'open', entry_id: 'e2' }, 'the button does the same');
});

test('a locked status event clears the entries at once', async () => {
  deliver({ type: 'status', state: 'locked', database: 'Test.kdbx' });
  assert.deepEqual(rows(), ['Pending logins', 'example.comNot saved yet · new']);
  assert.equal($('state').querySelector('b').textContent, 'Oxkey is locked');
  assert.equal($('status').textContent, 'Oxkey (Mac) · Test.kdbx · locked');

  // After the unlock the list loads again.
  sent.length = 0;
  deliver({ type: 'status', state: 'unlocked', database: 'Test.kdbx' });
  await tick();
  assert.deepEqual(sent, [{ type: 'list', query: '' }]);
});

test('the new-password button asks the background, which answers with the new entry form', () => {
  $('generate').click();
  assert.deepEqual(sent.at(-1), { type: 'generate_page' });
  deliver({ type: 'form', title: 'example.com', url: 'https://example.com', password: 'Gen3rated', groups: { id: 'root', name: 'Root', children: [] } });
  assert.equal($('f-password').value, 'Gen3rated');
  assert.ok(!$('form').hidden);
});

test('a pending login can be discarded by its ✕ or Cmd+Backspace, without opening it', () => {
  deliver({ type: 'status', state: 'unlocked', database: 'Test.kdbx' });
  deliver({ type: 'entries', query: $('q').value.trim(), state: 'ready', site: 'example.com', sections: [] });
  deliver({ type: 'pending', logins: [{ id: 'p1', site: 'example.com', username: 'new' }] });
  deliver({ type: 'saved' }); // back to the list, whatever pane the tests before left open
  sent.length = 0;
  $('list').querySelector('.forget').click();
  assert.deepEqual(sent, [{ type: 'forget', id: 'p1' }]);
  key('Backspace', { metaKey: true });
  assert.deepEqual(sent.at(-1), { type: 'forget', id: 'p1' });
  assert.equal(sent.length, 2);
});
