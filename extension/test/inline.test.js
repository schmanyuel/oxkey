import { test } from 'node:test';
import assert from 'node:assert/strict';
import { load } from './load.js';

const SCRIPTS = ['detect.js', 'fill.js', 'inline.js'];
const tick = () => new Promise((r) => setTimeout(r, 20));

// Fake extension API; closed shadow roots are opened so the test can look inside.
function page(fixture) {
  const sent = [];
  let listener;
  const window = load(fixture, SCRIPTS, (w) => {
    w.chrome = {
      runtime: {
        sendMessage: async (m) => { sent.push(m); return { ok: true }; },
        onMessage: { addListener: (l) => { listener = l; } },
        getURL: (p) => `chrome-extension://test/${p}`,
      },
    };
    const attach = w.Element.prototype.attachShadow;
    w.Element.prototype.attachShadow = function (o) { return attach.call(this, { ...o, mode: 'open' }); };
  });
  const doc = window.document;
  return {
    window, doc, sent,
    message: (m, reply = () => {}) => listener(m, {}, reply),
    icons: () => Array.from(doc.querySelector('oxkey-icons')?.shadowRoot.querySelectorAll('button') ?? []),
    dropdown: () => doc.querySelector('oxkey-dropdown'),
  };
}

test('icons for login and code fields, none for excluded inputs', () => {
  assert.equal(page('login-basic.html').icons().length, 2);
  assert.equal(page('otp-single.html').icons().length, 2);
  assert.equal(page('otp-split.html').icons().length, 1);
  const excluded = page('exclusions.html');
  assert.equal(excluded.doc.querySelector('oxkey-icons'), null);
});

test('an untrusted click on the icon does not open the dropdown', async () => {
  const p = page('login-basic.html');
  p.icons()[0].click();
  await tick();
  assert.equal(p.sent.length, 0);
  assert.equal(p.dropdown(), null);
});

test('shortcut opens the dropdown, close returns focus to the field', async () => {
  const p = page('login-basic.html');
  const pw = p.doc.getElementById('pw');
  pw.focus();
  p.message({ type: 'open-dropdown' });
  await tick();
  assert.equal(p.sent.length, 1);
  const { token, kind } = p.sent[0];
  assert.equal(kind, 'password');
  const frame = p.dropdown().shadowRoot.querySelector('iframe');
  assert.equal(frame.src, `chrome-extension://test/ui/dropdown.html#${token}`);
  assert.notEqual(p.doc.activeElement, pw);

  p.message({ type: 'dropdown-close', token: 'someone-else' });
  assert.ok(p.dropdown());
  p.message({ type: 'dropdown-close', token });
  assert.equal(p.dropdown(), null);
  assert.equal(p.doc.activeElement, pw);
});

test('fill message fills the login of the field and closes', async () => {
  const p = page('login-basic.html');
  p.doc.getElementById('email').focus();
  p.message({ type: 'open-dropdown' });
  await tick();
  const { token } = p.sent[0];
  p.message({ type: 'fill', token, kind: 'username', username: 'me@example.com', password: 'hunter2' });
  assert.equal(p.doc.getElementById('email').value, 'me@example.com');
  assert.equal(p.doc.getElementById('pw').value, 'hunter2');
  assert.equal(p.dropdown(), null);
  assert.equal(p.doc.activeElement, p.doc.getElementById('email'));
});

test('shortcut without a focused field does nothing', async () => {
  const p = page('login-basic.html');
  p.message({ type: 'open-dropdown' });
  await tick();
  assert.equal(p.sent.length, 0);
});

test('generated password: reports the form username, fills both new-password fields', async () => {
  const p = page('signup.html');
  assert.equal(p.icons().length, 3);
  p.doc.getElementById('email').value = ' me@example.com ';
  p.doc.getElementById('pw').focus();
  p.message({ type: 'open-dropdown' });
  await tick();
  const { token, kind } = p.sent[0];
  assert.equal(kind, 'new-password');
  let username;
  p.message({ type: 'dropdown-username', token }, (r) => { username = r; });
  assert.equal(username, 'me@example.com');
  p.message({ type: 'fill', token, kind: 'new-password', password: 'g3n-p4ss' });
  assert.equal(p.doc.getElementById('pw').value, 'g3n-p4ss');
  assert.equal(p.doc.getElementById('pw2').value, 'g3n-p4ss');
  assert.equal(p.doc.getElementById('email').value, 'me@example.com');
  assert.equal(p.dropdown(), null);
});
