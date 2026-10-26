import { test } from 'node:test';
import assert from 'node:assert/strict';
import { load } from './load.js';

function page(fixture) {
  const window = load(fixture, ['detect.js', 'fill.js']);
  const doc = window.document;
  return {
    window, doc,
    fill: window.OxkeyFill,
    fields: window.OxkeyDetect.findFields(doc),
    $: (sel) => doc.querySelector(sel),
    values: () => Array.from(doc.querySelectorAll('input'), (el) => el.value),
  };
}

test('setValue fires input and change that bubble out of shadow roots', () => {
  const { fill, $, doc } = page('login-basic.html');
  const seen = [];
  doc.addEventListener('input', (e) => seen.push([e.type, e.bubbles, e.composed]));
  doc.addEventListener('change', (e) => seen.push([e.type, e.bubbles, e.composed]));
  fill.setValue($('#email'), 'me@example.com');
  assert.equal($('#email').value, 'me@example.com');
  assert.deepEqual(seen, [['input', true, true], ['change', true, true]]);
});

test('setValue gets past a value setter on the element (React style)', () => {
  const { fill, $, window } = page('login-basic.html');
  const el = $('#email');
  Object.defineProperty(el, 'value', { configurable: true, get: () => '', set: () => {} });
  fill.setValue(el, 'me@example.com');
  const native = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').get;
  assert.equal(native.call(el), 'me@example.com');
});

test('fillLogin fills username and password of the focused form only', () => {
  const { fill, fields, $, values } = page('login-basic.html');
  fill.fillLogin(fields, $('#pw'), { username: 'me@example.com', password: 'pw1' });
  assert.deepEqual(values(), ['me@example.com', 'pw1', '']);
});

test('fillLogin keeps a field when the entry has no value for it', () => {
  const { fill, fields, $ } = page('login-basic.html');
  $('#email').value = 'typed@example.com';
  fill.fillLogin(fields, $('#email'), { username: '', password: 'pw1' });
  assert.equal($('#email').value, 'typed@example.com');
  assert.equal($('#pw').value, 'pw1');
});

test('fillLogin on a signup form leaves the new-password fields alone', () => {
  const { fill, fields, $, values } = page('signup.html');
  fill.fillLogin(fields, $('#email'), { username: 'me@example.com', password: 'pw1' });
  assert.deepEqual(values(), ['', 'me@example.com', '', '']);
});

test('fillCode puts one digit into each box', () => {
  const { fill, fields, values } = page('otp-split.html');
  fill.fillCode(fields[0], '123456');
  assert.deepEqual(values(), ['1', '2', '3', '4', '5', '6']);
});

test('fillCode puts the whole code into a single field', () => {
  const { fill, fields, values } = page('otp-single.html');
  fill.fillCode(fields[0], '482 913');
  assert.deepEqual(values(), ['482913', '']);
});

test('fillNewPassword fills password and confirmation of the form', () => {
  const { fill, fields, $, values } = page('signup.html');
  fill.fillNewPassword(fields, $('form'), 'vT7#qLm2');
  assert.deepEqual(values(), ['', '', 'vT7#qLm2', 'vT7#qLm2']);
});

test('fillNewPassword leaves the current password alone', () => {
  const { fill, fields, $ } = page('change-password.html');
  fill.fillNewPassword(fields, $('form'), 'new1');
  assert.deepEqual([$('#cur').value, $('#new').value, $('#conf').value], ['', 'new1', 'new1']);
});
