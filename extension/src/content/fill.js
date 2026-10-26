// Puts values into page fields so that frameworks (React, Vue, Angular) notice them.
// Classic script, uses fields from OxkeyDetect.findFields.
(() => {
  const nativeSetter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;

  // The prototype setter bypasses value setters a page puts on the element itself.
  function setValue(input, value) {
    nativeSetter.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
    input.dispatchEvent(new Event('change', { bubbles: true, composed: true }));
  }

  // Formless fields belong together when they live in the same document or shadow root.
  const sameForm = (a, b) => (a.form ? a.form === b.form : !b.form && a.el.getRootNode() === b.el.getRootNode());

  function fillLogin(fields, focused, { username, password }) {
    const at = fields.find((f) => f.el === focused);
    if (!at) return;
    const pick = (kind) => (at.kind === kind ? at : fields.find((f) => f.kind === kind && sameForm(f, at)));
    const user = pick('username');
    const pass = pick('password');
    if (user && username) setValue(user.el, username);
    if (pass && password) setValue(pass.el, password);
  }

  function fillCode(field, code) {
    const digits = code.replace(/\s/g, '');
    if (!field.group) return setValue(field.el, digits);
    field.group.forEach((box, i) => setValue(box, digits[i] ?? ''));
  }

  function fillNewPassword(fields, form, password) {
    for (const f of fields) if (f.kind === 'new-password' && f.form === form) setValue(f.el, password);
  }

  globalThis.OxkeyFill = { setValue, sameForm, fillLogin, fillCode, fillNewPassword };
})();
