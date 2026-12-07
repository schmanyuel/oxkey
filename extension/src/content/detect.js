// Finds login, new-password and one-time-code fields on a page.
// Classic script: content scripts share one isolated world, so this defines a global.
(() => {
  const EXCLUDED = /zip|postal|plz|card|cvc|cvv|iban|phone|telefon|captcha|search|suche/i;
  const NEW_HINT = /register|sign.?up|create|new|neu|confirm|bestätig|wiederhol|change|ändern/i;
  const LOGIN_HINT = /log.?in|sign.?in|anmeld/i;
  const CURRENT_HINT = /current|old|bisherig|aktuell/i;
  const OTP_HINT = /otp|totp|2fa|mfa|one.?time|verification|code|token|bestätigungscode/i;
  const TEXT = new Set(['text', 'email', 'tel', 'number']);
  const WATCHED = {
    childList: true, subtree: true, attributes: true,
    attributeFilter: ['type', 'hidden', 'style', 'class', 'disabled', 'readonly', 'autocomplete', 'aria-hidden'],
  };

  // Password fields the user marked as new ones (toolbar or icon menu); the page gave no hint.
  const forced = new WeakSet();
  const tokens = (el) => (el.getAttribute('autocomplete') ?? '').toLowerCase().split(/\s+/);
  // Steps out of shadow roots to their host.
  const parent = (n) => n.parentElement ?? n.getRootNode().host ?? null;
  const ownText = (el) => [el.name, el.id, el.placeholder, el.getAttribute('aria-label'),
    ...Array.from(el.labels ?? [], (l) => l.textContent)].join(' ');
  const formText = (form) => (form ? [form.id, form.getAttribute('name'), form.getAttribute('action'), form.className].join(' ') : '');

  function visible(el) {
    const r = el.getBoundingClientRect();
    if (r.width < 1 || r.height < 1 || getComputedStyle(el).visibility === 'hidden') return false;
    for (let n = el; n; n = parent(n)) {
      if (n.getAttribute('aria-hidden') === 'true' || getComputedStyle(n).display === 'none') return false;
    }
    return true;
  }

  function usable(el) {
    if (el.disabled || el.readOnly || (el.type !== 'password' && !TEXT.has(el.type))) return false;
    if (tokens(el).some((t) => t.startsWith('cc-') || t.startsWith('tel') || t === 'postal-code')) return false;
    return !EXCLUDED.test(`${el.name} ${el.id}`) && visible(el);
  }

  function* roots(root) {
    yield root;
    for (const el of root.querySelectorAll('*')) if (el.shadowRoot) yield* roots(el.shadowRoot);
  }

  // Classifies the usable inputs of one form (or of one formless document/shadow root) into `out`.
  function classify(inputs, form, out) {
    const passwords = inputs.filter((el) => el.type === 'password');
    const formIsNew = NEW_HINT.test(formText(form)) && !LOGIN_HINT.test(formText(form));
    passwords.forEach((el, i) => {
      const ac = tokens(el);
      const text = ownText(el);
      // What the page says about a field wins over the user's mark, so a current password stays one.
      const isNew = ac.includes('new-password') ? true
        : ac.includes('current-password') || CURRENT_HINT.test(text) ? false
        : forced.has(el) || NEW_HINT.test(text) || i > 0 || formIsNew;
      out.set(el, { el, kind: isNew ? 'new-password' : 'password', form });
    });

    // Split one-time code: 4 to 8 one-character boxes in a row count as one field.
    const boxes = new Set();
    let run = [];
    const endRun = () => {
      if (run.length >= 4 && run.length <= 8) out.set(run[0], { el: run[0], kind: 'otp', form, group: run });
      run.forEach((el) => boxes.add(el));
      run = [];
    };
    for (const el of inputs) {
      if (el.type !== 'password' && el.maxLength === 1) run.push(el);
      else endRun();
    }
    endRun();

    const texts = inputs.filter((el) => el.type !== 'password' && !boxes.has(el));
    for (const el of texts) {
      const max = el.maxLength;
      const numeric = el.getAttribute('inputmode') === 'numeric' || (max >= 4 && max <= 8);
      if (tokens(el).includes('one-time-code') || (OTP_HINT.test(ownText(el)) && numeric)) {
        out.set(el, { el, kind: 'otp', form });
      }
    }

    // Username: tagged by autocomplete, else the last text/email input before the first password.
    const named = texts.filter((el) => (el.type === 'text' || el.type === 'email') && !out.has(el));
    let user = named.find((el) => tokens(el).some((t) => t === 'username' || t === 'email'));
    if (!user && passwords.length) {
      const first = inputs.indexOf(passwords[0]);
      user = named.filter((el) => inputs.indexOf(el) < first).at(-1);
    }
    if (user) out.set(user, { el: user, kind: 'username', form });
  }

  function findFields(root) {
    const inputs = [];
    for (const r of roots(root)) inputs.push(...Array.from(r.querySelectorAll('input')).filter(usable));
    const groups = new Map();
    for (const el of inputs) {
      const key = el.form ?? el.getRootNode();
      if (!groups.has(key)) groups.set(key, []);
      groups.get(key).push(el);
    }
    const out = new Map();
    for (const group of groups.values()) classify(group, group[0].form, out);
    return inputs.filter((el) => out.has(el)).map((el) => out.get(el));
  }

  // Calls onChange (debounced 100 ms) when the page or one of its open shadow roots changes.
  // Returns a function that stops watching.
  function watch(doc, onChange) {
    const seen = new WeakSet();
    let timer;
    const observeAll = () => {
      for (const r of roots(doc)) {
        if (!seen.has(r)) { seen.add(r); observer.observe(r, WATCHED); }
      }
    };
    const observer = new MutationObserver(() => {
      clearTimeout(timer);
      timer = setTimeout(() => { observeAll(); onChange(); }, 100);
    });
    observeAll();
    return () => { clearTimeout(timer); observer.disconnect(); };
  }

  globalThis.OxkeyDetect = { findFields, watch, force: (els) => els.forEach((el) => forced.add(el)) };
})();
