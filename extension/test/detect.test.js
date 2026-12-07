import { test } from 'node:test';
import assert from 'node:assert/strict';
import { load } from './load.js';

// [id or name, kind] for every detected field, in document order.
function detect(fixture, prepare) {
  const window = load(fixture, ['detect.js']);
  prepare?.(window.document);
  return window.OxkeyDetect.findFields(window.document);
}
// Array.from: the result comes from the jsdom realm, deepStrictEqual compares prototypes.
const brief = (fields) => Array.from(fields, (f) => [f.el.id || f.el.name, f.kind]);
const tick = () => new Promise((r) => setTimeout(r, 150));

test('login form: email and password', () => {
  const fields = detect('login-basic.html');
  assert.deepEqual(brief(fields), [['email', 'username'], ['pw', 'password']]);
  assert.equal(fields[0].form, fields[1].form);
  assert.equal(fields[0].form.getAttribute('action'), '/session');
});

test('two-step login: username field alone', () => {
  assert.deepEqual(brief(detect('login-two-step.html')), [['user', 'username']]);
});

test('signup: email, password and confirmation are new passwords', () => {
  assert.deepEqual(brief(detect('signup.html')), [
    ['email', 'username'], ['pw', 'new-password'], ['pw2', 'new-password'],
  ]);
});

test('change password: current stays a password, new and confirm are new', () => {
  assert.deepEqual(brief(detect('change-password.html')), [
    ['cur', 'password'], ['new', 'new-password'], ['conf', 'new-password'],
  ]);
});

test('one-time code fields', () => {
  assert.deepEqual(brief(detect('otp-single.html')), [['otp', 'otp'], ['sms', 'otp']]);
});

test('split one-time code: six boxes are one field', () => {
  const fields = detect('otp-split.html');
  assert.equal(fields.length, 1);
  assert.equal(fields[0].kind, 'otp');
  assert.equal(fields[0].group.length, 6);
  assert.equal(fields[0].el, fields[0].group[0]);
});

test('login inside an open shadow root', () => {
  const fields = detect('shadow.html', (doc) => {
    const root = doc.getElementById('host').attachShadow({ mode: 'open' });
    root.append(doc.getElementById('widget').content.cloneNode(true));
  });
  assert.deepEqual(brief(fields), [['user', 'username'], ['pw', 'password']]);
});

test('address, card, phone, captcha and search fields are left alone', () => {
  assert.deepEqual(brief(detect('exclusions.html')), []);
});

test('hidden, disabled, readonly and zero-size fields are left alone', () => {
  assert.deepEqual(brief(detect('hidden.html')), []);
});

test('watch reports changes once per burst, also inside shadow roots', async () => {
  const window = load('login-two-step.html', ['detect.js']);
  const doc = window.document;
  let calls = 0;
  const stop = window.OxkeyDetect.watch(doc, () => calls++);

  const host = doc.createElement('div');
  host.attachShadow({ mode: 'open' }).innerHTML = '<form><input id="u"></form>';
  doc.body.append(host);
  doc.body.append(doc.createElement('p'));
  await tick();
  assert.equal(calls, 1);

  host.shadowRoot.querySelector('form').insertAdjacentHTML('beforeend', '<input type="password" id="late">');
  await tick();
  assert.equal(calls, 2);
  assert.ok(window.OxkeyDetect.findFields(doc).some((f) => f.el.id === 'late'));

  stop();
  doc.body.append(doc.createElement('p'));
  await tick();
  assert.equal(calls, 2);
});

test('force: a password field without hints becomes a new password', () => {
  const window = load('login-basic.html', ['detect.js']);
  const { findFields, force } = window.OxkeyDetect;
  assert.deepEqual(brief(findFields(window.document)), [['email', 'username'], ['pw', 'password']]);
  force([window.document.getElementById('pw')]);
  assert.deepEqual(brief(findFields(window.document)), [['email', 'username'], ['pw', 'new-password']]);
});

test('force never turns a field the page marked as the current password into a new one', () => {
  const window = load('change-password.html', ['detect.js']);
  const { findFields, force } = window.OxkeyDetect;
  const before = brief(findFields(window.document));
  force(Array.from(window.document.querySelectorAll('input[type=password]')));
  assert.deepEqual(brief(findFields(window.document)), before);
});
