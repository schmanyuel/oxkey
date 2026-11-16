import { test } from 'node:test';
import assert from 'node:assert/strict';
import { groupOptions } from '../src/ui/common.js';

test('groupOptions labels nested groups with their path below the root', () => {
  const tree = { id: 'r', name: 'Database', children: [
    { id: 'a', name: 'Internet', children: [{ id: 'b', name: 'Shopping', children: [] }] },
    { id: 'c', name: 'Work', children: [] },
  ] };
  assert.deepEqual(groupOptions(tree), [
    ['r', 'Database'], ['a', 'Internet'], ['b', 'Internet › Shopping'], ['c', 'Work'],
  ]);
});
