import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

const here = (p) => new URL(p, import.meta.url);

// Opens a fixture in jsdom and evaluates classic content scripts in its window,
// the way the browser runs them in the page's isolated world.
export function load(fixture, scripts = []) {
  const dom = new JSDOM(readFileSync(here(`fixtures/${fixture}`)), {
    url: 'https://example.com/',
    runScripts: 'outside-only',
  });
  const { window } = dom;
  // jsdom has no layout: elements get a fixed size unless their style says 0.
  window.HTMLElement.prototype.getBoundingClientRect = function () {
    const s = window.getComputedStyle(this);
    const w = s.width === '0px' ? 0 : 100;
    const h = s.height === '0px' ? 0 : 20;
    return { x: 0, y: 0, top: 0, left: 0, width: w, height: h, right: w, bottom: h };
  };
  for (const s of scripts) window.eval(readFileSync(here(`../src/content/${s}`), 'utf8'));
  return window;
}
