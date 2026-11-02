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
globalThis.chrome = { runtime: { connect: () => ({ postMessage() {}, onMessage: { addListener: (l) => { deliver = l; } } }) } };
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
