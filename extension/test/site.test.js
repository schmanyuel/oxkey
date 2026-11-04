import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mentionsSite } from '../src/site.js';

test('a password containing the site name is flagged', () => {
  assert.equal(mentionsSite('https://github.com/login', 'Github.2026'), true);
  assert.equal(mentionsSite('https://www.github.com/', 'xGITHUBx!'), true);
  assert.equal(mentionsSite('https://login.example.co.uk/', 'my-example-pw'), true);
});

test('other passwords, short names, IPs and bad URLs are not', () => {
  assert.equal(mentionsSite('https://github.com/', 'k3#vQ9!zLm'), false);
  assert.equal(mentionsSite('https://www.com/', 'wwwcom'), false);
  assert.equal(mentionsSite('https://ab.com/', 'ab1234'), false);
  assert.equal(mentionsSite('http://192.168.1.1/', '192168'), false);
  assert.equal(mentionsSite('nonsense', 'nonsense'), false);
});
