// card.js in jsdom: the saved view holds 1400ms, hover pauses it, Escape dismisses at once.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

const html = readFileSync(new URL('../src/ui/card.html', import.meta.url), 'utf8');
const { window } = new JSDOM(html, { url: 'chrome-extension://ext/ui/card.html#tok', pretendToBeVisual: true });
globalThis.window = window;
globalThis.document = window.document;
globalThis.location = window.location;
globalThis.Option = window.Option;
const sent = [];
let deliver;
globalThis.chrome = { runtime: { connect: () => ({ postMessage: (m) => sent.push(m), onMessage: { addListener: (l) => { deliver = l; } } }) } };
await import('../src/ui/card.js');

const timers = [];
const real = { setTimeout: globalThis.setTimeout, clearTimeout: globalThis.clearTimeout };
globalThis.setTimeout = (f, ms) => { timers.push({ f, ms, live: true }); return timers.length - 1; };
globalThis.clearTimeout = (i) => { if (timers[i]) timers[i].live = false; };

test('login known elsewhere: add the URL to an entry, or save a new one with a group', () => {
  const $ = (id) => document.getElementById(id);
  document.documentElement.matches = () => false;
  deliver({ type: 'view', site: 'example.com', username: 'me', error: null, check: { kind: 'elsewhere',
    candidates: [{ id: 'k1', title: 'Shop', username: 'me', url: 'https://shop.example/in' },
      { id: 'k2', title: 'App', username: 'me', url: 'androidapp://com.example.shop' }],
    groups: { id: 'root', name: 'Root', children: [] } } });
  assert.equal($('question').textContent, 'Add example.com to an existing entry?');
  assert.equal($('primary-label').textContent, 'Add URL');
  assert.equal($('entry-list').querySelector('input:checked').value, 'k1');
  assert.deepEqual([...$('entry-list').querySelectorAll('.ox-sub')].map((e) => e.textContent).slice(0, 2),
    ['shop.example', 'com.example.shop']);
  assert.equal($('group-box').hidden, true);
  const fresh = $('entry-list').querySelector('input[value=""]');
  fresh.checked = true;
  fresh.dispatchEvent(new window.Event('change', { bubbles: true }));
  assert.equal($('group-box').hidden, false);
  assert.equal($('primary-label').textContent, 'Save');
});

test('saved view: status text, 4s hold, hover pauses, escape dismisses', (ctx) => {
  ctx.after(() => Object.assign(globalThis, real));
  document.documentElement.matches = () => true; // the pointer is still over the card after the click
  deliver({ type: 'view', site: 'example.com', username: 'me', check: { kind: 'new', groups: { id: 'root', name: 'Root', children: [] } }, error: null });
  assert.equal(document.getElementById('saved').hidden, true);
  const live = document.getElementById('live');
  assert.equal(live.getAttribute('role'), 'status');
  assert.equal(live.hidden, false);
  assert.equal(live.closest('[hidden]'), null);
  assert.equal(live.textContent, '');
  deliver({ type: 'view', done: 'saved' });
  const box = document.getElementById('saved');
  assert.equal(box.hidden, false);
  assert.equal(live.textContent, 'Saved to Oxkey');
  assert.equal(live.closest('[hidden]'), null);
  assert.equal(document.querySelector('.body').hidden, true);
  assert.deepEqual(timers.filter((t) => t.live).map((t) => t.ms), [4000]);

  document.documentElement.dispatchEvent(new window.Event('mouseenter'));
  assert.equal(timers.filter((t) => t.live).length, 0);
  document.documentElement.dispatchEvent(new window.Event('mouseleave'));
  const t = timers.filter((x) => x.live);
  assert.deepEqual(t.map((x) => x.ms), [4000]);
  t[0].f();
  assert.equal(sent.filter((m) => m.type === 'dismiss').length, 1);

  document.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Escape' }));
  assert.equal(sent.filter((m) => m.type === 'dismiss').length, 2);
  assert.ok(!sent.some((m) => m.type === 'act'));

  const before = sent.length;
  document.getElementById('open').dispatchEvent(new window.Event('click'));
  assert.equal(sent.length, before, 'untrusted clicks are ignored');
});
