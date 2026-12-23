// Field icon and dropdown host. The icons live in one closed shadow root, so the page cannot
// reach them and moving them does not wake the field watcher. The dropdown itself is an
// extension page in an iframe inside a top-layer popover; values only arrive from the
// background through runtime messages.
(() => {
  const api = globalThis.browser ?? globalThis.chrome;
  const { findFields, watch, force } = globalThis.OxkeyDetect;
  const KINDS = new Set(['username', 'password', 'new-password', 'otp']);
  const ICON = 20;
  const KEYHOLE = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="188 188 648 648" aria-hidden="true"><circle cx="512" cy="512" r="277" fill="none" stroke="currentColor" stroke-width="72"/><path fill="currentColor" d="M512 368a82 82 0 0 1 47 149l25 159H440l25-159a82 82 0 0 1 47-149z"/></svg>';
  const CHECK = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.5l3.2 3.2L13 4.8" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>';
  const svg = (src) => document.importNode(new DOMParser().parseFromString(src, 'image/svg+xml').documentElement, true);
  // #e0661a keeps 3:1 against white and against near-black inputs.
  const ICON_CSS = `
    /* Durations mirror the --dur-* tokens in ui/theme.css (not visible from this shadow root). */
    button { all: initial; position: fixed; width: ${ICON}px; height: ${ICON}px; display: grid; place-items: center;
      color: #e0661a; cursor: pointer; border-radius: 5px; pointer-events: auto; transition: transform 120ms ease-out; }
    button:hover { color: #c4510e; }
    button:active { transform: scale(0.92); }
    button[hidden] { display: none; }
    button[data-open] { outline: 1.5px solid #e0661a; outline-offset: 1px; }
    svg { width: 16px; height: 16px; display: block; transition: opacity 120ms var(--ease-in, ease-in); }
    svg + svg { position: absolute; opacity: 0; }
    button[data-filled] svg { opacity: 0; transition-duration: 90ms; }
    button[data-filled] svg + svg { opacity: 1; }
    .ring { position: fixed; box-sizing: border-box; border: 2px solid #e0661a; border-radius: 4px; pointer-events: none;
      opacity: 0; animation: ring 440ms linear forwards; }
    @keyframes ring { 0% { opacity: 0; } 20% { opacity: 1; } 100% { opacity: 0; } }
    @media (prefers-color-scheme: dark) { button:hover { color: #ff9a4d; } }
    @media (prefers-reduced-motion: reduce) { button, svg { transition: none; } .ring { animation: none; } }`;
  // Motion only on the popover inside the shadow root; the host must stay at opacity 1 (intact()).
  // The durations here mirror the --dur-* tokens in ui/theme.css; the shadow root cannot see them.
  // Dropdown 180ms in, 120ms out; card 220ms in, 140ms out. Placed above the field, it slides up.
  const FRAME_CSS = (width, height) => `
    [popover] { all: initial; position: fixed; margin: 0; padding: 0; border: 0; background: none; overflow: visible;
      transition: opacity 180ms cubic-bezier(.2,.8,.2,1), transform 180ms cubic-bezier(.2,.8,.2,1); }
    @starting-style { [popover]:popover-open { opacity: 0; transform: translateY(-4px); } }
    @starting-style { [popover][data-place="above"]:popover-open { opacity: 0; transform: translateY(4px); } }
    [popover][data-state="leaving"] { opacity: 0; transform: translateY(-2px); pointer-events: none;
      transition-duration: 120ms; transition-timing-function: cubic-bezier(.4,0,1,1); }
    [popover][data-place="above"][data-state="leaving"] { transform: translateY(2px); }
    :host(oxkey-card) [popover] { transition-duration: 220ms; }
    @starting-style { :host(oxkey-card) [popover]:popover-open { opacity: 0; transform: translateY(-8px); } }
    :host(oxkey-card) [popover][data-state="leaving"] { transform: translateY(-4px); transition-duration: 140ms; }
    @media (prefers-reduced-motion: reduce) { [popover], :host(oxkey-card) [popover] { transition: none; } }
    iframe { display: block; width: ${width}px; height: ${height}px; border: 0; border-radius: 10px; color-scheme: normal;
      box-shadow: 0 14px 34px rgba(110, 50, 20, 0.22), 0 1px 3px rgba(0, 0, 0, 0.12); }`;

  let fields = [];
  const icons = new Map(); // input element -> {button, field}
  let iconRoot = null;
  let open = null; // {token, field, host, pop, frame, observer, onOutside}
  let card = null; // {token, host, pop, frame}
  let leaving = null; // {host, timer}: at most one closed popover still fading out

  function flushLeaving() {
    if (!leaving) return;
    clearTimeout(leaving.timer);
    leaving.host.remove();
    leaving = null;
  }

  // Removes a closed host, after its exit transition unless motion is reduced (or unknown).
  // The caller has already dropped its state; the fading popover is inert and not clickable.
  function leave(host, pop, ms) {
    flushLeaving();
    if (globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches !== false) { host.remove(); return; }
    pop.inert = true;
    pop.dataset.state = 'leaving';
    const done = () => { if (leaving?.host === host) flushLeaving(); };
    leaving = { host, timer: setTimeout(done, ms) };
    pop.addEventListener('transitionend', done, { once: true });
  }

  // Deepest focused element, through open shadow roots.
  function focused() {
    let el = document.activeElement;
    while (el?.shadowRoot?.activeElement) el = el.shadowRoot.activeElement;
    return el;
  }

  // A page CSP without 'unsafe-inline' drops a <style> element (WebKit), leaving the browser's
  // default frames. A constructed sheet is not covered by it. Where a content script cannot
  // adopt one (Firefox's wrappers), the <style> element remains.
  function addStyle(root, css) {
    try {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(css);
      root.adoptedStyleSheets = [sheet];
    } catch {
      const style = document.createElement('style');
      style.textContent = css;
      root.append(style);
    }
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
    addStyle(iconRoot, ICON_CSS);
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
      button.append(svg(KEYHOLE), svg(CHECK));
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

  // The dropdown and the card stay only while the page leaves them visible.
  function intact(host) {
    if (!host?.isConnected) return false;
    return [host, document.documentElement, document.body].every((el) => {
      if (!el) return true;
      const s = getComputedStyle(el);
      return s.opacity === '1' && s.visibility !== 'hidden' && s.display !== 'none';
    });
  }

  // Is the host the topmost thing at (x, y) of its iframe?
  function verify(host, frame, { x, y }) {
    if (!intact(host)) return false;
    const r = frame.getBoundingClientRect();
    return document.elementsFromPoint?.(r.left + x, r.top + y)[0] === host;
  }

  // An extension page in an iframe, in a top-layer popover inside a closed shadow root.
  function frameHost(tag, page, width, height) {
    const host = document.createElement(tag);
    const root = host.attachShadow({ mode: 'closed' });
    addStyle(root, FRAME_CSS(width, height));
    const pop = document.createElement('div');
    pop.popover = 'manual';
    const frame = document.createElement('iframe');
    // The theme goes along: a framed page may see another prefers-color-scheme than the page it is in.
    const [path, hash] = page.split('#');
    const theme = globalThis.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
    frame.src = `${api.runtime.getURL(path)}?theme=${theme}#${hash}`;
    pop.append(frame);
    root.append(pop);
    return { host, pop, frame };
  }

  async function openDropdown(field) {
    close(false);
    // randomUUID needs a secure context; plain http pages get filled too (with a warning).
    const token = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, '0')).join('');
    const reply = await api.runtime.sendMessage({ type: 'dropdown-open', token, kind: field.kind }).catch(() => null);
    if (!reply?.ok) return;

    icons.get(field.el)?.button.setAttribute('data-open', '');
    const { host, pop, frame: iframe } = frameHost('oxkey-dropdown', `ui/dropdown.html#${token}`, 300, 120);

    const anchor = (field.group ? field.group[0] : field.el).getBoundingClientRect();
    const below = innerHeight - anchor.bottom >= 160 || anchor.top < 160;
    pop.style.left = `${Math.round(Math.max(4, Math.min(anchor.left, innerWidth - 304)))}px`;
    if (below) pop.style.top = `${Math.round(anchor.bottom + 4)}px`;
    else { pop.style.bottom = `${Math.round(innerHeight - anchor.top + 4)}px`; pop.dataset.place = 'above'; }

    flushLeaving();
    document.documentElement.append(host);
    pop.showPopover?.();

    const observer = new MutationObserver(() => { if (!intact(host)) close(false); });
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
    const { field, host, pop, observer, onOutside, onMove } = open;
    open = null;
    icons.get(field.el)?.button.removeAttribute('data-open');
    observer.disconnect();
    document.removeEventListener('pointerdown', onOutside, true);
    document.removeEventListener('focusin', onOutside, true);
    removeEventListener('scroll', onMove, true);
    removeEventListener('resize', onMove);
    leave(host, pop, 120);
    if (refocus) field.el.focus();
  }

  function fill(m) {
    const field = fields.find((f) => f.el === open.field.el) ?? open.field;
    if (m.kind === 'otp') globalThis.OxkeyFill.fillCode(field, m.code);
    else if (m.kind === 'new-password') globalThis.OxkeyFill.fillNewPassword(findFields(document), field.form, m.password);
    else globalThis.OxkeyFill.fillLogin(findFields(document), field.el, m);
    flashFilled(icons.get(field.el), filledEls(field, m.kind));
  }

  // Elements the fill touched: the code boxes, the form's new passwords, or its login fields.
  function filledEls(field, kind) {
    if (kind === 'otp') return field.group ?? [field.el];
    const want = kind === 'new-password' ? ['new-password'] : ['username', 'password'];
    return findFields(document)
      .filter((f) => want.includes(f.kind) && globalThis.OxkeyFill.sameForm(f, field) && f.el.value)
      .map((f) => f.el);
  }

  let rings = [];
  const clearRings = () => { rings.forEach((r) => r.remove()); rings = []; };
  addEventListener('scroll', clearRings, true);
  addEventListener('resize', clearRings);

  // Check on the icon for 900ms and a brief ring on the filled fields. No overlay when motion
  // is reduced or unknown; the glyph swap then is instant (CSS).
  function flashFilled(icon, els) {
    if (!icon) return;
    clearTimeout(icon.timer);
    icon.button.setAttribute('data-filled', '');
    icon.timer = setTimeout(() => icon.button.removeAttribute('data-filled'), 900);
    if (globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches !== false) return;
    clearRings();
    for (const el of els) {
      const r = el.getBoundingClientRect();
      const ring = document.createElement('div');
      ring.className = 'ring';
      ring.style.cssText = `left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${r.height}px;pointer-events:none`;
      const gone = () => { ring.remove(); rings = rings.filter((x) => x !== ring); };
      ring.addEventListener('animationend', gone);
      setTimeout(gone, 600);
      iconRoot.append(ring);
      rings.push(ring);
    }
  }

  // What the user typed as username in the field's form; the generated entry gets it.
  const usernameOf = (field) => findFields(document)
    .find((f) => f.kind === 'username' && globalThis.OxkeyFill.sameForm(f, field))?.el.value.trim() ?? '';

  // Fill from the toolbar popup: the focused login field's form, else the first login form.
  // Only on the page the background checked the entry against; the tab may have navigated since.
  function popupFill(m) {
    if (window !== top || typeof m.url !== 'string' || location.origin !== new URL(m.url).origin) return false;
    const all = findFields(document);
    const login = (f) => f.kind === 'username' || f.kind === 'password';
    const at = all.find((f) => login(f) && f.el === focused()) ?? all.find(login);
    if (!at) return false;
    globalThis.OxkeyFill.fillLogin(all, at.el, m);
    return true;
  }

  // From the toolbar or the icon menu: the focused password field (else the first) and the other
  // password fields of its form count as new passwords, and the generator opens under it. For pages
  // whose signup form gives no hint. Only on the page the background looked at.
  function generateHere(m) {
    if (window !== top || typeof m.url !== 'string' || location.origin !== new URL(m.url).origin) return false;
    const all = findFields(document);
    const passwords = all.filter((f) => f.el.type === 'password');
    const near = all.find((f) => f.el === focused()); // a focused email field points at its form
    const at = passwords.find((f) => f.el === focused())
      ?? (near && passwords.find((f) => globalThis.OxkeyFill.sameForm(f, near))) ?? passwords[0];
    if (!at) return false;
    force(passwords.filter((f) => globalThis.OxkeyFill.sameForm(f, at)).map((f) => f.el));
    scan();
    // The page's own current-password field stays a login field; the dropdown opens on a new one.
    const isNew = (f) => f.kind === 'new-password' && globalThis.OxkeyFill.sameForm(f, at);
    const field = fields.find((f) => f.el === at.el && isNew(f)) ?? fields.find(isNew);
    if (field) openDropdown(field);
    return !!field;
  }

  // Save card at the top right of the top frame. It takes the focus; the background closes it.
  // The same card slot also shows the passkey picker (`ui/passkey.html`).
  function showCard(token, page = 'ui/card.html') {
    if (window !== top || card?.token === token) return;
    closeCard();
    const { host, pop, frame } = frameHost('oxkey-card', `${page}#${token}`, 320, 150);
    pop.style.top = '12px';
    pop.style.right = '12px';
    flushLeaving();
    document.documentElement.append(host);
    pop.showPopover?.();
    card = { token, host, pop, frame };
    frame.focus();
  }

  function closeCard() {
    if (card) leave(card.host, card.pop, 140);
    card = null;
  }

  api.runtime.onMessage.addListener((m, _sender, sendResponse) => {
    if (m?.type === 'open-dropdown') {
      const field = document.hasFocus() && fields.find((f) => f.el === focused() || f.group?.includes(focused()));
      if (field) openDropdown(field);
      return false;
    }
    if (m?.type === 'popup-fill') { sendResponse(popupFill(m)); return false; }
    if (m?.type === 'generate-here') { sendResponse(generateHere(m)); return false; }
    if (m?.type === 'card-show' && typeof m.token === 'string') {
      showCard(m.token, m.page === 'ui/passkey.html' ? m.page : undefined);
      return false;
    }
    if (card && m?.token === card.token) {
      if (m.type === 'card-verify') sendResponse(verify(card.host, card.frame, m.point));
      else if (m.type === 'card-resize') card.frame.style.height = `${Math.min(Math.max(m.height, 40), 520)}px`;
      else if (m.type === 'card-close') closeCard();
      return false;
    }
    if (!open || m?.token !== open.token) return false;
    if (m.type === 'dropdown-verify') sendResponse(verify(open.host, open.frame, m.point));
    else if (m.type === 'dropdown-username') sendResponse(usernameOf(open.field));
    else if (m.type === 'dropdown-resize') open.frame.style.height = `${Math.min(Math.max(m.height, 40), 520)}px`;
    else if (m.type === 'dropdown-close') close(true);
    else if (m.type === 'fill') { fill(m); close(true); }
    return false;
  });

  scan();
  watch(document, scan);
  // The page URL comes from the sender on the background's side, never from here.
  globalThis.OxkeySubmit.watch(document, (login) => {
    api.runtime.sendMessage({ type: 'submitted', ...login }).catch(() => {});
  });
  // A card from before the navigation that usually follows a submit shows again.
  if (window === top) {
    api.runtime.sendMessage({ type: 'card-pending' }).then((r) => r?.token && showCard(r.token), () => {});
  }
  addEventListener('scroll', layout, { capture: true, passive: true });
  addEventListener('resize', layout, { passive: true });
})();
