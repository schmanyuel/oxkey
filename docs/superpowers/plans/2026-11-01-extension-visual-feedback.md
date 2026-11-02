# Extension Visual Feedback and Motion Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The browser extension confirms what it does (open, fill, save) with quiet, fast motion, and stays fully usable with `prefers-reduced-motion`.

**Architecture:** Motion tokens live in `extension/src/ui/theme.css` (extension pages) and are mirrored in the content script's closed shadow-root CSS (`inline.js`). Enter/exit of dropdown and card is driven from `inline.js` on the popover element (`pop`) inside the closed shadow root; closing stays logically synchronous, only the DOM removal waits for the exit. Fill confirmation is an overlay plus an icon glyph swap in the same shadow root, never a style on page elements. The save card gets a success state through a new `done` view from the background.

**Tech Stack:** Plain JS MV3 (Chromium + Firefox), CSS transitions/keyframes, `node:test` + jsdom.

**Spec:** No separate spec. Motion spec: table in the 2026-11-01 UI Designer report, condensed into "Motion table" below. Roadmap item: `docs/ROADMAP.md` > Browser > "visual feedback and motion".

## Global Constraints

- Mode is Operate: only `opacity` and `transform`; never animate `width`, `height`, `top`, `left`; no springs, blur, glow, bounce, emoji.
- Tokens (verbatim): `--dur-fast: 120ms`, `--dur-enter: 180ms`, `--dur-exit: 120ms`, `--dur-state: 200ms`, `--ease-out: cubic-bezier(.2,.8,.2,1)`, `--ease-in: cubic-bezier(.4,0,1,1)`. Card enter is 220ms, card exit 140ms.
- Never set `style`/`class`/attributes on `host`, `documentElement` or `body`, and never animate their opacity: `intact()` requires `opacity === '1'` and the MutationObserver closes otherwise. Animate only `pop`/`iframe` inside the shadow root or content inside the extension page.
- Cause precedes effect: fill, save and clipboard never wait for an animation.
- Every `@keyframes`/transition has a `prefers-reduced-motion: reduce` rule; the existing `transition: none` rule does not stop animations.
- No new dependencies. Clean-room, MIT. Firefox manifest version bumps (AMO never reuses a number).

## Review Focus

- Open, close, open within 120ms: the old exiting host is removed at once, no two popovers overlap.
- Click or Enter during the exit window must not trigger a second fill or save (token dead, `pop` inert).
- Focus returns to the field synchronously on close; never left inside a fading iframe.
- Page scrolls or resizes during the fill overlay: overlay is removed, not mis-placed.
- Save card: Esc during the success hold dismisses at once; hover/focus pauses the timer; buttons stay disabled (no double save).
- Reduced motion on, or no `matchMedia` (jsdom): everything removes instantly and tests stay synchronous.

## Motion table (condensed)

| Surface | Enter | Exit | Reduced motion |
|---|---|---|---|
| Dropdown `pop` | opacity 0 to 1 + translateY(-4px) to 0, 180ms ease-out (origin flips when placed above) | opacity to 0 + translateY(-2px), 120ms ease-in | removed instantly |
| Card / passkey picker `pop` | opacity + translateY(-8px) to 0, 220ms | opacity + translateY(-4px), 140ms | removed instantly |
| Field icon | `data-open` ring (1.5px outline `#e0661a`) while the dropdown is open | n/a | ring without transition |
| Fill confirmation | glyph crossfade keyhole to check 90ms, hold 900ms, back 120ms; overlay ring on filled fields fade in 90ms, out 350ms | n/a | single opacity blink, no scale |
| Loading row | text, spinner after 150ms delay, `min-height` 56px | n/a | static "..." |
| State swap (locked/offline/error), rows | opacity 0 to 1, 140ms | n/a | none |
| Card success | form crossfades to "Saved to Oxkey" + check, hold 1400ms, then card exit | | static check, same hold |

Deliberately not animated: arrow-key selection, dropdown height, TOTP ring (rows are re-rendered every second), icon appearance on load, clipboard (no copy button exists today), toolbar popup close after fill.

## File Structure

- Modify `extension/src/ui/theme.css`: tokens, state/row fade, spinner, success state, reduced-motion.
- Modify `extension/src/content/inline.js`: `FRAME_CSS`, `ICON_CSS`, `leave()`, `flashFilled()`.
- Modify `extension/src/ui/dropdown.js`, `dropdown.html`, `card.js`, `card.html`: loading delay, success state.
- Modify `extension/src/background.js`: `done` view and `dismiss` for `decide`.
- Tests: `extension/test/inline.test.js`, new `extension/test/motion.test.js` (CSS rules), `extension/test/background.test.js`.
- Docs: `README.md` (Features), `docs/ROADMAP.md` tick.

---

### Task 1: Motion tokens and reduced-motion rules

**Files:** Modify `extension/src/ui/theme.css`; Create `extension/test/motion.test.js`.

**Interfaces:**
- Produces: CSS custom properties from Global Constraints on `:root`; `--ease` kept as `var(--dur-fast) var(--ease-out)`; under `prefers-reduced-motion: reduce` the `--dur-*` values are `1ms` and `animation: none !important` is set.

- [ ] **Step 1: Write the failing test** `motion.test.js`: reads `theme.css`, `inline.js` and the `ui/*.html` files; asserts (a) every token name above is declared; (b) for each file, if it contains `@keyframes` or `animation:`, it also contains a `prefers-reduced-motion: reduce` block that mentions `animation`.
- [ ] **Step 2:** Run `cd extension && npm test` and confirm the token assertions fail.
- [ ] **Step 3:** Add the tokens and extend the existing reduced-motion block to `* { transition: none !important; animation: none !important; }`.
- [ ] **Step 4:** Run `npm test`; expect pass. Commit `feat(extension): motion tokens and reduced-motion rule`.

### Task 2: Dropdown and card enter/exit

**Files:** Modify `extension/src/content/inline.js` (`FRAME_CSS`, `frameHost`, `openDropdown`, `close`, `showCard`, `closeCard`); Test `extension/test/inline.test.js`.

**Interfaces:**
- Produces: `leave(host, pop, ms)` in `inline.js`: if `matchMedia?.('(prefers-reduced-motion: reduce)').matches !== false` (reduced motion or no `matchMedia`) it calls `host.remove()` at once; otherwise it sets `pop.inert = true`, `pop.dataset.state = 'leaving'`, removes the host after `ms` (timeout; `transitionend` as early exit) and returns. Module state `leaving` holds at most one host; `flushLeaving()` removes it immediately and is called at the start of `openDropdown` and `showCard`.
- `FRAME_CSS` gains `[popover]` transitions (opacity, transform) with `data-state="leaving"` and `@starting-style` rules for enter, per the Motion table, plus a reduced-motion block.

- [ ] **Step 1: Failing tests** in `inline.test.js`, with `window.matchMedia = () => ({ matches: false })` stubbed: (a) `dropdown-close` makes a later wrong-token or repeated message a no-op but leaves the host connected with `pop.dataset.state === 'leaving'` and `pop.inert`; after the exit time it is gone; (b) `openDropdown` right after a close removes the leaving host immediately (exactly one `oxkey-dropdown` in the DOM); (c) a `fill` message during the leaving window does nothing (no second `fillLogin`); (d) `activeElement` is the field right after `close(true)`. The existing synchronous tests keep passing because jsdom has no `matchMedia`.
- [ ] **Step 2:** Run `npm test`; expect the new tests to fail.
- [ ] **Step 3:** Implement `leave`/`flushLeaving`, wire `close()` and `closeCard()` to it (state, listeners, observer and refocus remain synchronous), add the `FRAME_CSS` rules. Do not touch `host` styles or `verify`.
- [ ] **Step 4:** Run `npm test`; expect pass. Commit `feat(extension): animate dropdown and card enter and exit`.

### Task 3: Fill confirmation (icon glyph and overlay)

**Files:** Modify `extension/src/content/inline.js` (`ICON_CSS`, `fill`, new `flashFilled`); Test `extension/test/inline.test.js`.

**Interfaces:**
- Produces: `flashFilled(icon, els)` in `inline.js`: sets `button.dataset.filled = ''` for 900ms and draws one `pointer-events: none` overlay `div` per element in `els` into `iconRoot` (rect from `getBoundingClientRect`, 2px `#e0661a` outline, fade in 90ms then out 350ms, removed on `animationend` or after 600ms). `scroll` and `resize` remove overlays at once. `ICON_CSS` gains the `button[data-open]` ring and the check glyph (second SVG built with the same `DOMParser` path as `KEYHOLE`, with `xmlns`).
- Consumes: `icons.get(field.el)`, `findFields`.

- [ ] **Step 1: Failing tests:** after a `fill` message, `iconRoot` (open shadow via the test patch) contains an overlay per filled login field, the icon button has `data-filled`, and a dispatched `scroll` removes the overlays. Without `matchMedia` the overlays are skipped and only `data-filled` toggles.
- [ ] **Step 2:** Run; expect fail.
- [ ] **Step 3:** Implement. `fill(m)` stays first; `flashFilled` is called after it and before `close(true)`; `data-open` is set in `openDropdown` and cleared in `close`.
- [ ] **Step 4:** Run `npm test`; expect pass. Commit `feat(extension): confirm fills with icon check and field ring`.

### Task 4: Dropdown content states

**Files:** Modify `extension/src/ui/theme.css`, `extension/src/ui/dropdown.html`, `extension/src/ui/dropdown.js`.

**Interfaces:** `#state[data-state]` and the row list fade in with `--dur-state`; the loading state shows text first and a 14px spinner (`.spin`, 2px `--accent-line` arc, 700ms linear) only after 150ms via `animation-delay`; `#state` has `min-height: 56px`. Rows are not animated per row (the OTP tick re-renders them every second).

- [ ] **Step 1:** Add the CSS and `.spin` markup, plus reduced-motion variants (static "...", no fade) covered by Task 1's test.
- [ ] **Step 2:** Run `npm test`; expect pass. Visual check happens in Task 6. Commit `feat(extension): quiet loading and state transitions in the dropdown`.

### Task 5: Save card success state

**Files:** Modify `extension/src/background.js` (`decide`, the success `card-close`), `extension/src/ui/card.js`, `extension/src/ui/card.html`, `extension/src/ui/theme.css`; Test `extension/test/background.test.js`.

**Interfaces:**
- Produces: `cardView(login, error)` unchanged; new view `{ type: 'view', done: 'saved' }` posted by `decide` after a successful `save`; the card port message `{ type: 'dismiss' }` makes the background send the existing `card-close`. `busy` stays set from the click until dismiss.
- `card.js` on `done`: swaps the form for "Saved to Oxkey" with a check (stroke-dashoffset draw 160ms), starts a 1400ms timer, pauses while `:hover` or focus is inside, posts `dismiss` when it ends; Escape posts `dismiss` immediately. Failure keeps the card open with the error line faded in (existing `SAVE_ERRORS`).

- [ ] **Step 1: Failing background tests:** a successful `save` posts the `done` view and does not send `card-close`; a following `dismiss` sends `card-close`; a second `save` click while `busy` is ignored; `never` and `later` still close at once.
- [ ] **Step 2:** Run `npm test`; expect fail.
- [ ] **Step 3:** Implement background and card changes; success text gets `role="status"` so screen readers announce it.
- [ ] **Step 4:** Run `npm test`; expect pass. Commit `feat(extension): show a saved state before the card closes`.

### Task 6: Verify in real browsers, docs, release build

**Files:** Modify `README.md`, `docs/ROADMAP.md`, `extension/manifest.firefox.json` (version bump).

- [ ] **Step 1:** `make extension`; load `target/extension/chromium` in Helium and `target/extension/firefox` temporarily in Firefox. On a login page check: open/close/open quickly, fill (icon check and ring), Esc during enter, scroll during the ring, save card success and Esc, locked and offline states, passkey picker enter/exit, dark mode, and macOS "Reduce motion" on (no movement, nothing stuck).
- [ ] **Step 2:** Tick the item in `docs/ROADMAP.md`, add a line to README Features, bump the Firefox manifest version, `make extension`, run `graphify update .`.
- [ ] **Step 3:** Commit `docs: extension motion and feedback`. Merge to `main` with `--ff-only`; do not push without asking.
