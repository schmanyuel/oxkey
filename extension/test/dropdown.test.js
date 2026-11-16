// dropdown.js in jsdom: the state fade restarts when the state changes, not on a same-state re-render.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

const html = readFileSync(new URL('../src/ui/dropdown.html', import.meta.url), 'utf8');
const { window } = new JSDOM(html, { url: 'chrome-extension://ext/ui/dropdown.html', pretendToBeVisual: true });
globalThis.window = window;
globalThis.document = window.document;
globalThis.location = window.location;
let deliver;
const sent = [];
globalThis.chrome = { runtime: { connect: () => ({ postMessage: (m) => sent.push(m), onMessage: { addListener: (l) => { deliver = l; } } }) } };
const realSetInterval = globalThis.setInterval;
globalThis.setInterval = () => 0; // the OTP ticker would keep node alive
await import('../src/ui/dropdown.js');
globalThis.setInterval = realSetInterval;

test('state fade restarts only when the state value changes', () => {
  const box = document.getElementById('state');
  let restarts = 0;
  let v = '';
  Object.defineProperty(box.style, 'animation', { get: () => v, set: (x) => { v = x; if (x === 'none') restarts++; } });
  const view = (state) => deliver({ type: 'view', site: 'example.com', kind: 'login', state, entries: [] });
  view('loading'); assert.equal(restarts, 1);
  view('loading'); assert.equal(restarts, 1);
  view('locked'); assert.equal(restarts, 2);
  view('locked'); assert.equal(restarts, 2);
  assert.equal(v, '');
});

test('cmd+e opens the selected login in Oxkey, but not for generated passwords', () => {
  const view = (kind) => deliver({ type: 'view', site: 'example.com', kind, state: 'ready',
    entries: [{ id: 'e1', title: 'Example', username: 'me' }] });
  const press = (init) => document.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'e', cancelable: true, ...init }));
  view('login');
  sent.length = 0;
  press({});
  assert.equal(sent.some((m) => m.type === 'open'), false, 'plain e does nothing');
  press({ metaKey: true });
  assert.deepEqual(sent.filter((m) => m.type === 'open'), [{ type: 'open', entry_id: 'e1' }]);
  view('new-password');
  sent.length = 0;
  press({ metaKey: true });
  assert.equal(sent.some((m) => m.type === 'open'), false);
});
