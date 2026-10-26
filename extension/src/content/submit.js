// Notices when a login form is sent: form submit, a click on its submit button, Enter in it.
// Classic script, uses OxkeyDetect.findFields.
(() => {
  const { findFields } = globalThis.OxkeyDetect;
  const SUBMIT = 'button:not([type]), button[type=submit], input[type=submit], [role=button]';

  // The form's login; null without a password. The new password wins on change-password forms.
  function loginOf(form) {
    const fields = findFields(form.ownerDocument).filter((f) => f.form === form);
    const value = (kind) => fields.find((f) => f.kind === kind)?.el.value ?? '';
    const password = value('new-password') || value('password');
    return password ? { username: value('username').trim(), password } : null;
  }

  // Calls onSubmit({username, password}) once per submit: a click on the button, the submit event
  // it causes and an Enter that does both all count once.
  function watch(doc, onSubmit) {
    let last = null; // {form, login, at}
    const report = (form) => {
      if (!form) return;
      const login = loginOf(form);
      if (!login) return;
      const now = Date.now();
      const same = last && last.form === form && now - last.at < 1000
        && last.login.username === login.username && last.login.password === login.password;
      last = { form, login, at: now };
      if (!same) onSubmit(login);
    };
    // composedPath: the real target inside open shadow roots.
    const target = (e) => e.composedPath()[0];
    doc.addEventListener('submit', (e) => report(target(e)), true);
    doc.addEventListener('click', (e) => {
      const button = target(e).closest?.(SUBMIT);
      if (button) report(button.form ?? button.closest('form'));
    }, true);
    doc.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && target(e).tagName === 'INPUT') report(target(e).form);
    }, true);
  }

  globalThis.OxkeySubmit = { watch };
})();
