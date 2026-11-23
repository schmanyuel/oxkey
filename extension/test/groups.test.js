// Group picker and save choices (ui/common.js) in jsdom, on the card's markup.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';

const html = readFileSync(new URL('../src/ui/card.html', import.meta.url), 'utf8').replace(/<script[^]*?<\/script>/g, '');
const { window } = new JSDOM(html, { pretendToBeVisual: true });
globalThis.document = window.document;
const { groupNodes, saveChoices } = await import('../src/ui/common.js');

const tree = { id: 'r', name: 'Database', children: [
  { id: 'a', name: 'Internet', children: [{ id: 'b', name: 'Shopping', children: [] }] },
  { id: 'c', name: 'Work', children: [{ id: 'd', name: 'Workshop', children: [] }] },
] };
const $ = (id) => document.getElementById(id);
const key = (el, k) => {
  const e = new window.KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true });
  el.dispatchEvent(e);
  return e;
};
const rows = () => [...document.querySelectorAll('.gp-row')].map((li) => li.querySelector('.ox-title').textContent);
const input = () => document.querySelector('.gp-filter input');

test('groupNodes: paths below the root, depth and parent', () => {
  assert.deepEqual(groupNodes(tree).map((n) => [n.id, n.path.join('/'), n.depth, n.parent, n.kids]), [
    ['r', '', 0, null, true], ['a', 'Internet', 1, 'r', true], ['b', 'Internet/Shopping', 2, 'a', false],
    ['c', 'Work', 1, 'r', true], ['d', 'Work/Workshop', 2, 'c', false],
  ]);
});

test('new login: last group preselected, tree, filter, keys stay inside the picker', () => {
  let resized = 0;
  const choices = saveChoices(() => resized++);
  choices.render({ site: 'example.com', username: 'me', check: { kind: 'new', groups: tree, last_group: 'b' } }, true);
  assert.equal($('entries').hidden, true);
  assert.equal($('group-box').hidden, false);
  assert.equal(document.querySelector('.gp-path').textContent, 'Internet › ');
  assert.equal(document.querySelector('.gp-leaf').textContent, 'Shopping');
  assert.deepEqual(choices.current(), { action: 'save', choice: 'b' });

  const field = document.querySelector('.gp-field');
  field.click();
  assert.equal(resized, 1);
  // Open: the branch with the current group unfolded, Work folded; the cursor on the current group.
  assert.deepEqual(rows(), ['Database', 'Internet', 'Shopping', 'Work']);
  assert.equal(document.querySelector('[aria-selected="true"]').dataset.id, 'b');
  key(input(), 'ArrowDown');
  key(input(), 'ArrowRight'); // unfolds Work
  assert.deepEqual(rows(), ['Database', 'Internet', 'Shopping', 'Work', 'Workshop']);

  input().value = 'shop';
  input().dispatchEvent(new window.Event('input'));
  assert.deepEqual(rows(), ['Shopping', 'Workshop']);
  assert.equal(document.querySelectorAll('.gp-row .ox-sub')[1].textContent, 'Work');
  key(input(), 'ArrowDown');
  let outside = 0;
  const count = () => outside++;
  document.addEventListener('keydown', count);
  const enter = key(input(), 'Enter');
  document.removeEventListener('keydown', count);
  assert.ok(enter.defaultPrevented);
  assert.equal(outside, 0, 'Enter chooses, it does not save');
  assert.equal(document.querySelector('.gp-pop').hidden, true);
  assert.deepEqual(choices.current(), { action: 'save', choice: 'd' });

  // A new view keeps the user's choice; a fresh one goes back to the last group.
  choices.render({ site: 'example.com', username: 'me', check: { kind: 'new', groups: tree, last_group: 'b' }, error: 'locked' });
  assert.equal(choices.current().choice, 'd');
  choices.render({ site: 'example.com', username: 'me', check: { kind: 'new', groups: tree, last_group: 'b' } }, true);
  assert.equal(choices.current().choice, 'b');
});

test('changed password: the entry by default, "New entry" asks for the group and saves new', () => {
  const choices = saveChoices();
  const check = { kind: 'changed', groups: tree, last_group: 'a', candidates: [{ id: 'e1', title: 'Example', username: 'me' }, { id: 'e2', title: 'Example 2', username: 'me' }] };
  choices.render({ site: 'example.com', username: 'me', check }, true);
  assert.equal($('entries').hidden, false);
  assert.equal($('group-box').hidden, true);
  assert.equal($('question').textContent, 'Update password?');
  assert.deepEqual(choices.current(), { action: 'save', choice: 'e1' });
  assert.equal(choices.entry(), 'e1');

  const radios = [...$('entry-list').querySelectorAll('input')];
  assert.equal(radios.length, 3);
  radios[2].click();
  assert.equal($('group-box').hidden, false);
  assert.equal($('primary-label').textContent, 'Save');
  assert.equal($('question').textContent, 'Save as new entry for example.com?');
  assert.deepEqual(choices.current(), { action: 'save_new', choice: 'a' });
  assert.equal(choices.entry(), undefined);
});
