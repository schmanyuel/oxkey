import { test } from 'node:test';
import assert from 'node:assert/strict';
import { load } from './load.js';

// Loads a fixture with the submit watcher; returns the window and every reported login.
function page(fixture) {
  const window = load(fixture, ['detect.js', 'fill.js', 'submit.js']);
  const reports = [];
  window.OxkeySubmit.watch(window.document, (login) => reports.push(login));
  return { window, doc: window.document, reports };
}

const submit = (form) => form.dispatchEvent(new form.ownerDocument.defaultView.Event('submit', { bubbles: true, cancelable: true }));

test('submit reports username and password', () => {
  const p = page('login-basic.html');
  p.doc.getElementById('email').value = ' me@example.com ';
  p.doc.getElementById('pw').value = 'hunter2';
  submit(p.doc.forms[0]);
  assert.deepEqual(p.reports.map((r) => ({ ...r })), [{ username: 'me@example.com', password: 'hunter2' }]);
});

test('a click on the submit button and the submit event report once', () => {
  const p = page('login-basic.html');
  p.doc.getElementById('email').value = 'me@example.com';
  p.doc.getElementById('pw').value = 'hunter2';
  p.doc.forms[0].addEventListener('submit', (e) => e.preventDefault());
  p.doc.querySelector('button').click(); // jsdom fires the submit event as well
  submit(p.doc.forms[0]);
  assert.equal(p.reports.length, 1);
});

test('Enter in the password field reports', () => {
  const p = page('login-basic.html');
  const pw = p.doc.getElementById('pw');
  pw.value = 'hunter2';
  pw.dispatchEvent(new p.window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  assert.equal(p.reports.length, 1);
  assert.equal(p.reports[0].username, '');
});

test('change-password form reports the new password', () => {
  const p = page('change-password.html');
  p.doc.getElementById('cur').value = 'old';
  p.doc.getElementById('new').value = 'n3w';
  p.doc.getElementById('conf').value = 'n3w';
  submit(p.doc.forms[0]);
  assert.equal(p.reports.length, 1);
  assert.equal(p.reports[0].password, 'n3w');
});

test('an empty password reports nothing', () => {
  const p = page('login-basic.html');
  p.doc.getElementById('email').value = 'me@example.com';
  submit(p.doc.forms[0]);
  assert.equal(p.reports.length, 0);
});

test('a search form reports nothing', () => {
  const p = page('exclusions.html');
  p.doc.querySelector('[name=q]').value = 'shoes';
  submit(p.doc.forms[0]);
  assert.equal(p.reports.length, 0);
});

test('a type=button click reports nothing', () => {
  const p = page('login-basic.html');
  p.doc.getElementById('pw').value = 'hunter2';
  const b = p.doc.querySelector('button');
  b.type = 'button';
  b.click();
  assert.equal(p.reports.length, 0);
});
