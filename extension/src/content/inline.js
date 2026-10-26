// Field icon and dropdown host. The icons live in one closed shadow root, so the page cannot
// reach them and moving them does not wake the field watcher. The dropdown itself is an
// extension page in an iframe inside a top-layer popover; values only arrive from the
// background through runtime messages.
(() => {
  const api = globalThis.browser ?? globalThis.chrome;
  const { findFields, watch } = globalThis.OxkeyDetect;
  const KINDS = new Set(['username', 'password', 'new-password', 'otp']);
  const ICON = 20;
  const KEYHOLE = '<svg viewBox="188 188 648 648" aria-hidden="true"><circle cx="512" cy="512" r="277" fill="none" stroke="currentColor" stroke-width="72"/><path fill="currentColor" d="M512 368a82 82 0 0 1 47 149l25 159H440l25-159a82 82 0 0 1 47-149z"/></svg>';
  // #e0661a keeps 3:1 against white and against near-black inputs.
  const ICON_CSS = `
    button { all: initial; position: fixed; width: ${ICON}px; height: ${ICON}px; display: grid; place-items: center;
      color: #e0661a; cursor: pointer; border-radius: 5px; pointer-events: auto; transition: transform 120ms ease-out; }
    button:hover { color: #c4510e; }
    button:active { transform: scale(0.92); }
    button[hidden] { display: none; }
    svg { width: 16px; height: 16px; display: block; }
    @media (prefers-color-scheme: dark) { button:hover { color: #ff9a4d; } }
    @media (prefers-reduced-motion: reduce) { button { transition: none; } }`;
  const DROPDOWN_CSS = `
    [popover] { all: initial; position: fixed; margin: 0; padding: 0; border: 0; background: none; overflow: visible; }
    iframe { display: block; width: 300px; height: 120px; border: 0; border-radius: 10px; color-scheme: normal;
      box-shadow: 0 14px 34px rgba(110, 50, 20, 0.22), 0 1px 3px rgba(0, 0, 0, 0.12); }`;

  let fields = [];
  const icons = new Map(); // input element -> {button, field}
  let iconRoot = null;
  let open = null; // {token, field, host, pop, frame, observer, onOutside}

  // Deepest focused element, through open shadow roots.
  function focused() {
    let el = document.activeElement;
    while (el?.shadowRoot?.activeElement) el = el.shadowRoot.activeElement;
    return el;
  }

  function ensureIconRoot() {
    if (iconRoot) return iconRoot;
    const host = document.createElement('oxkey-icons');
    host.style.setProperty('all', 'initial', 'important');
    host.style.setProperty('position', 'fixed', 'important');
    host.style.setProperty('top', '0', 'important');
    host.style.setProperty('left', '0', 'important');
    host.style.setProperty('z-index', '2147483647', 'important');
    host.style.setProperty('pointer-events', 'none', 'important');
    iconRoot = host.attachShadow({ mode: 'closed' });
    const style = document.createElement('style');
    style.textContent = ICON_CSS;
    iconRoot.append(style);
    document.documentElement.append(host);
    return iconRoot;
  }

  function placeIcon({ button, field }) {
    // Split codes get the icon right of the last box, other fields at their right edge.
    const anchor = field.group ? field.group.at(-1) : field.el;
    const r = anchor.getBoundingClientRect();
    button.hidden = r.width < 1 || r.height < 1 || r.bottom < 0 || r.top > innerHeight;
    const left = field.group ? r.right + 4 : r.right - ICON - 6;
    button.style.left = `${Math.round(left)}px`;
    button.style.top = `${Math.round(r.top + (r.height - ICON) / 2)}px`;
  }

  let frame = 0;
  const layout = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => icons.forEach(placeIcon));
  };

  function scan() {
    fields = findFields(document).filter((f) => KINDS.has(f.kind));
    const live = new Set(fields.map((f) => f.el));
    for (const [el, icon] of icons) {
      if (!live.has(el)) { icon.button.remove(); icons.delete(el); }
    }
    for (const field of fields) {
      const known = icons.get(field.el);
      if (known) { known.field = field; continue; }
      const button = document.createElement('button');
      button.type = 'button';
      button.tabIndex = -1;
      button.setAttribute('aria-label', 'Fill with Oxkey');
      button.innerHTML = KEYHOLE;
      const icon = { button, field };
      // Keep the focus in the field; open only for clicks the browser made.
      button.addEventListener('mousedown', (e) => e.preventDefault());
      button.addEventListener('click', (e) => { if (e.isTrusted) openDropdown(icon.field); });
      ensureIconRoot().append(button);
      icons.set(field.el, icon);
    }
    if (open && !live.has(open.field.el)) close(false);
    layout();
  }

  // The dropdown stays only while the page leaves it visible.
  function intact() {
    if (!open?.host.isConnected) return false;
    return [open.host, document.documentElement, document.body].every((el) => {
      if (!el) return true;
      const s = getComputedStyle(el);
      return s.opacity === '1' && s.visibility !== 'hidden' && s.display !== 'none';
    });
  }

  // Is the dropdown the topmost thing at (x, y) of its iframe?
  function verify({ x, y }) {
    if (!intact()) return false;
    const r = open.frame.getBoundingClientRect();
    return document.elementsFromPoint?.(r.left + x, r.top + y)[0] === open.host;
  }

  async function openDropdown(field) {
    close(false);
    // randomUUID needs a secure context; plain http pages get filled too (with a warning).
    const token = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, '0')).join('');
    const reply = await api.runtime.sendMessage({ type: 'dropdown-open', token, kind: field.kind }).catch(() => null);
    if (!reply?.ok) return;

    const host = document.createElement('oxkey-dropdown');
    const root = host.attachShadow({ mode: 'closed' });
    const style = document.createElement('style');
    style.textContent = DROPDOWN_CSS;
    const pop = document.createElement('div');
    pop.popover = 'manual';
    const iframe = document.createElement('iframe');
    iframe.src = `${api.runtime.getURL('ui/dropdown.html')}#${token}`;
    pop.append(iframe);
    root.append(style, pop);

    const anchor = (field.group ? field.group[0] : field.el).getBoundingClientRect();
    const below = innerHeight - anchor.bottom >= 160 || anchor.top < 160;
    pop.style.left = `${Math.round(Math.max(4, Math.min(anchor.left, innerWidth - 304)))}px`;
    if (below) pop.style.top = `${Math.round(anchor.bottom + 4)}px`;
    else pop.style.bottom = `${Math.round(innerHeight - anchor.top + 4)}px`;

    document.documentElement.append(host);
    pop.showPopover?.();

    const observer = new MutationObserver(() => { if (!intact()) close(false); });
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ['style', 'class'], childList: true });
    if (document.body) observer.observe(document.body, { attributes: true, attributeFilter: ['style', 'class'] });
    observer.observe(host, { attributes: true });

    // Clicks or focus elsewhere in the page, scrolling and resizing close it.
    const onOutside = (e) => { if (e.target !== host) close(false); };
    const onMove = () => close(false);
    document.addEventListener('pointerdown', onOutside, true);
    document.addEventListener('focusin', onOutside, true);
    addEventListener('scroll', onMove, true);
    addEventListener('resize', onMove);
    open = { token, field, host, pop, frame: iframe, observer, onOutside, onMove };
    iframe.focus();
  }

  function close(refocus) {
    if (!open) return;
    const { field, host, observer, onOutside, onMove } = open;
    open = null;
    observer.disconnect();
    document.removeEventListener('pointerdown', onOutside, true);
    document.removeEventListener('focusin', onOutside, true);
    removeEventListener('scroll', onMove, true);
    removeEventListener('resize', onMove);
    host.remove();
    if (refocus) field.el.focus();
  }

  function fill(m) {
    const field = fields.find((f) => f.el === open.field.el) ?? open.field;
    if (m.kind === 'otp') globalThis.OxkeyFill.fillCode(field, m.code);
    else if (m.kind === 'new-password') globalThis.OxkeyFill.fillNewPassword(findFields(document), field.form, m.password);
    else globalThis.OxkeyFill.fillLogin(findFields(document), field.el, m);
  }

  // What the user typed as username in the field's form; the generated entry gets it.
  const usernameOf = (field) => findFields(document)
    .find((f) => f.kind === 'username' && globalThis.OxkeyFill.sameForm(f, field))?.el.value.trim() ?? '';

  api.runtime.onMessage.addListener((m, _sender, sendResponse) => {
    if (m?.type === 'open-dropdown') {
      const field = document.hasFocus() && fields.find((f) => f.el === focused() || f.group?.includes(focused()));
      if (field) openDropdown(field);
      return false;
    }
    if (!open || m?.token !== open.token) return false;
    if (m.type === 'dropdown-verify') sendResponse(verify(m.point));
    else if (m.type === 'dropdown-username') sendResponse(usernameOf(open.field));
    else if (m.type === 'dropdown-resize') open.frame.style.height = `${Math.min(Math.max(m.height, 40), 400)}px`;
    else if (m.type === 'dropdown-close') close(true);
    else if (m.type === 'fill') { fill(m); close(true); }
    return false;
  });

  scan();
  watch(document, scan);
  addEventListener('scroll', layout, { capture: true, passive: true });
  addEventListener('resize', layout, { passive: true });
})();
