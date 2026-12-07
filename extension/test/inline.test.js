import { test } from 'node:test';
import assert from 'node:assert/strict';
import { load } from './load.js';

const SCRIPTS = ['detect.js', 'fill.js', 'submit.js', 'inline.js'];
const tick = () => new Promise((r) => setTimeout(r, 20));

// Fake extension API; closed shadow roots are opened so the test can look inside.
function page(fixture, pendingCard = null, dark = false) {
  const sent = [];
  let listener;
  const window = load(fixture, SCRIPTS, (w) => {
    w.chrome = {
      runtime: {
        sendMessage: async (m) => {
          if (m.type === 'card-pending') return pendingCard && { token: pendingCard };
          sent.push(m);
          return { ok: true };
        },
        onMessage: { addListener: (l) => { listener = l; } },
        getURL: (p) => `chrome-extension://test/${p}`,
      },
    };
    if (dark) w.matchMedia = () => ({ matches: true });
    const attach = w.Element.prototype.attachShadow;
    w.Element.prototype.attachShadow = function (o) { return attach.call(this, { ...o, mode: 'open' }); };
  });
  const doc = window.document;
  return {
    window, doc, sent,
    message: (m, reply = () => {}) => listener(m, {}, reply),
    icons: () => Array.from(doc.querySelector('oxkey-icons')?.shadowRoot.querySelectorAll('button') ?? []),
    dropdown: () => doc.querySelector('oxkey-dropdown'),
    card: () => doc.querySelector('oxkey-card'),
  };
}

test('submit sends the login to the background', () => {
  const p = page('login-basic.html');
  p.doc.getElementById('email').value = 'me@example.com';
  p.doc.getElementById('pw').value = 'hunter2';
  p.doc.forms[0].dispatchEvent(new p.window.Event('submit', { bubbles: true, cancelable: true }));
  assert.deepEqual(p.sent.map((m) => ({ ...m })), [{ type: 'submitted', username: 'me@example.com', password: 'hunter2' }]);
});

test('a pending card shows again after a navigation and closes by token', async () => {
  const p = page('login-basic.html', 'abc');
  await tick();
  const frame = p.card().shadowRoot.querySelector('iframe');
  assert.equal(frame.src, 'chrome-extension://test/ui/card.html?theme=light#abc');
  p.message({ type: 'card-close', token: 'other' });
  assert.ok(p.card());
  p.message({ type: 'card-close', token: 'abc' });
  assert.equal(p.card(), null);
  p.message({ type: 'card-show', token: 'def' });
  assert.ok(p.card());
});

test('the card slot shows the passkey picker, and no other page', async () => {
  const p = page('login-basic.html');
  p.message({ type: 'card-show', token: 'pk1', page: 'ui/passkey.html' });
  assert.equal(p.card().shadowRoot.querySelector('iframe').src, 'chrome-extension://test/ui/passkey.html?theme=light#pk1');
  p.message({ type: 'card-show', token: 'pk2', page: 'ui/dropdown.html' });
  assert.equal(p.card().shadowRoot.querySelector('iframe').src, 'chrome-extension://test/ui/card.html?theme=light#pk2');
  p.message({ type: 'card-resize', token: 'pk2', height: 90 });
  assert.equal(p.card().shadowRoot.querySelector('iframe').style.height, '90px');
});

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

test('the frame gets the page\'s own dark setting', async () => {
  const p = page('login-basic.html', null, true);
  p.doc.getElementById('pw').focus();
  p.message({ type: 'open-dropdown' });
  await tick();
  assert.match(p.dropdown().shadowRoot.querySelector('iframe').src, /dropdown\.html\?theme=dark#/);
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
  assert.equal(frame.src, `chrome-extension://test/ui/dropdown.html?theme=light#${token}`);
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

test('popup fill fills the login form only on the origin the background checked', () => {
  const p = page('login-basic.html');
  let reply;
  p.message({ type: 'popup-fill', url: 'https://evil.example.org/login', username: 'me', password: 'pw' }, (r) => { reply = r; });
  assert.equal(reply, false);
  assert.equal(p.doc.getElementById('email').value, '');
  assert.equal(p.doc.getElementById('pw').value, '');

  p.message({ type: 'popup-fill', url: 'https://example.com/login?next=1', username: 'me', password: 'pw' }, (r) => { reply = r; });
  assert.equal(reply, true);
  assert.equal(p.doc.getElementById('email').value, 'me');
  assert.equal(p.doc.getElementById('pw').value, 'pw');
});

// Animated path: jsdom has no matchMedia, so these stub "no reduced motion".
const animated = (fixture) => {
  const p = page(fixture);
  p.window.matchMedia = () => ({ matches: false });
  return p;
};
const pop = (host) => host.shadowRoot.querySelector('div');
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

test('closed dropdown fades out: inert, dead token, focus back at once, removed after the exit', async () => {
  const p = animated('login-basic.html');
  const email = p.doc.getElementById('email');
  email.focus();
  p.message({ type: 'open-dropdown' });
  await tick();
  const { token } = p.sent[0];
  const host = p.dropdown();
  p.message({ type: 'dropdown-close', token });
  assert.equal(p.doc.activeElement, email);
  assert.ok(host.isConnected);
  assert.equal(pop(host).dataset.state, 'leaving');
  assert.equal(pop(host).inert, true);

  let username = 'unset';
  p.message({ type: 'dropdown-username', token }, (r) => { username = r; });
  assert.equal(username, 'unset');
  p.message({ type: 'fill', token, kind: 'username', username: 'me@example.com', password: 'hunter2' });
  assert.equal(email.value, '');
  assert.equal(p.doc.getElementById('pw').value, '');

  await wait(200);
  assert.equal(host.isConnected, false);
});

test('opening again during the exit removes the leaving dropdown at once', async () => {
  const p = animated('login-basic.html');
  p.doc.getElementById('pw').focus();
  p.message({ type: 'open-dropdown' });
  await tick();
  p.message({ type: 'dropdown-close', token: p.sent[0].token });
  assert.equal(p.doc.querySelectorAll('oxkey-dropdown').length, 1);
  p.message({ type: 'open-dropdown' });
  await tick();
  assert.equal(p.doc.querySelectorAll('oxkey-dropdown').length, 1);
  assert.equal(pop(p.dropdown()).dataset.state, undefined);
});

test('closed card fades out, a new card replaces it at once', async () => {
  const p = animated('login-basic.html');
  p.message({ type: 'card-show', token: 'c1' });
  const first = p.card();
  p.message({ type: 'card-close', token: 'c1' });
  assert.equal(pop(first).dataset.state, 'leaving');
  assert.equal(pop(first).inert, true);
  p.message({ type: 'card-resize', token: 'c1', height: 90 });
  assert.notEqual(first.shadowRoot.querySelector('iframe').style.height, '90px');
  p.message({ type: 'card-show', token: 'c2' });
  assert.equal(first.isConnected, false);
  assert.equal(p.doc.querySelectorAll('oxkey-card').length, 1);
});

const overlays = (p) => Array.from(p.doc.querySelector('oxkey-icons').shadowRoot.querySelectorAll('.ring'));
async function fillVia(p, msg) {
  p.message({ type: 'open-dropdown' });
  await tick();
  p.message({ type: 'fill', token: p.sent[0].token, ...msg });
}

test('fill confirms: check on the icon, a ring per filled login field, scroll removes the rings', async () => {
  const p = animated('login-basic.html');
  p.doc.getElementById('pw').focus();
  await fillVia(p, { kind: 'username', username: 'me@example.com', password: 'hunter2' });
  assert.equal(p.doc.getElementById('pw').value, 'hunter2');
  const rings = overlays(p);
  assert.equal(rings.length, 2);
  assert.equal(rings[0].style.pointerEvents, 'none');
  assert.ok(p.icons().some((b) => b.dataset.filled === ''));
  assert.equal(p.doc.documentElement.hasAttribute('style'), false);
  p.window.dispatchEvent(new p.window.Event('scroll'));
  assert.equal(overlays(p).length, 0);
});

test('data-open rings the icon while the dropdown is open', async () => {
  const p = animated('login-basic.html');
  p.doc.getElementById('pw').focus();
  p.message({ type: 'open-dropdown' });
  await tick();
  assert.equal(p.icons().filter((b) => b.dataset.open === '').length, 1);
  p.message({ type: 'dropdown-close', token: p.sent[0].token });
  assert.equal(p.icons().filter((b) => 'open' in b.dataset).length, 0);
});

test('without matchMedia the fill only toggles data-filled', async () => {
  const p = page('login-basic.html');
  p.doc.getElementById('pw').focus();
  await fillVia(p, { kind: 'username', username: 'me', password: 'pw' });
  assert.equal(overlays(p).length, 0);
  assert.ok(p.icons().some((b) => 'filled' in b.dataset));
});

test('generate-here turns the password field into a new-password field and opens the dropdown', async () => {
  const p = page('login-basic.html');
  let answer;
  p.message({ type: 'generate-here', url: 'https://example.com/login' }, (r) => { answer = r; });
  await tick();
  assert.equal(answer, true);
  assert.equal(p.sent[0].kind, 'new-password');
  assert.ok(p.dropdown());
  p.message({ type: 'fill', token: p.sent[0].token, kind: 'new-password', password: 'generated-1' });
  assert.equal(p.doc.getElementById('pw').value, 'generated-1');
  assert.equal(p.doc.getElementById('email').value, '');
});

test('generate-here answers false without a password field or for another origin', async () => {
  const none = page('login-two-step.html');
  let answer;
  none.message({ type: 'generate-here', url: 'https://example.com/' }, (r) => { answer = r; });
  assert.equal(answer, false);
  const other = page('login-basic.html');
  other.message({ type: 'generate-here', url: 'https://other.example/' }, (r) => { answer = r; });
  assert.equal(answer, false);
  await tick();
  assert.equal(none.sent.length + other.sent.length, 0);
});

test('every frame of the Oxkey UI has the orange border, in the page\'s dark setting too', async () => {
  const light = page('login-basic.html');
  light.message({ type: 'card-show', token: 'c1' });
  assert.match(light.card().shadowRoot.querySelector('style').textContent, /border: 1\.5px solid #e0661a/);
  assert.match(light.card().shadowRoot.querySelector('style').textContent, /prefers-color-scheme: dark[^}]*\{[^}]*#ff9a4d/);
});

test('generate-here with focus on an email field uses the password fields of that form', async () => {
  const p = page('two-forms.html');
  p.doc.getElementById('join-email').focus();
  p.message({ type: 'generate-here', url: 'https://example.com/' }, () => {});
  await tick();
  p.message({ type: 'fill', token: p.sent[0].token, kind: 'new-password', password: 'generated-2' });
  assert.equal(p.doc.getElementById('join-pw').value, 'generated-2');
  assert.equal(p.doc.getElementById('join-pw2').value, 'generated-2');
  assert.equal(p.doc.getElementById('login-pw').value, '');
});

test('generate-here skips a field the page marked as the current password', async () => {
  const p = page('change-password.html');
  let answer;
  p.message({ type: 'generate-here', url: 'https://example.com/' }, (r) => { answer = r; });
  await tick();
  assert.equal(answer, true);
  const current = p.doc.getElementById('cur');
  p.message({ type: 'fill', token: p.sent[0].token, kind: 'new-password', password: 'generated-3' });
  assert.equal(current.value, '');
  assert.equal(p.doc.getElementById('new').value, 'generated-3');
});
