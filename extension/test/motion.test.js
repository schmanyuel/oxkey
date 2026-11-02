// Motion tokens exist and every file with animations has a reduced-motion rule for them.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const files = ['ui/theme.css', 'content/inline.js', 'ui/card.html', 'ui/dropdown.html', 'ui/passkey.html'];
const read = (f) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');

test('motion tokens are declared', () => {
  const css = read('ui/theme.css');
  for (const t of ['--dur-fast: 120ms', '--dur-enter: 180ms', '--dur-exit: 120ms', '--dur-state: 200ms',
    '--ease-out: cubic-bezier(.2,.8,.2,1)', '--ease-in: cubic-bezier(.4,0,1,1)',
    '--ease: var(--dur-fast) var(--ease-out)']) assert.ok(css.includes(t), t);
});

test('reduced motion zeroes durations and stops animations', () => {
  const css = read('ui/theme.css');
  const block = css.slice(css.indexOf('prefers-reduced-motion: reduce'));
  assert.match(block, /--dur-fast: 1ms/);
  assert.match(block, /animation: none !important/);
});

for (const f of files) {
  test(`${f}: animations have a reduced-motion rule`, () => {
    const s = read(f);
    if (!/@keyframes|animation:/.test(s)) return;
    assert.match(s, /prefers-reduced-motion: reduce[\s\S]*animation/);
  });
}

test('dropdown loading spinner is delayed and the state box has a min height', () => {
  const css = read('ui/theme.css');
  assert.match(css, /\.spin[\s\S]*linear 150ms forwards/);
  assert.match(css, /\.state \{ min-height: 56px/);
});

test('dropdown restarts the fade only when the state value changes', () => {
  const js = read('ui/dropdown.js');
  assert.match(js, /dataset\.state !== view\.state[\s\S]*getAnimations/);
});
