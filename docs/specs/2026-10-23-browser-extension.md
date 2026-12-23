# Browser extension (via the Mac app)

Status: design, 2026-10-23. Mockups from the brainstorming session live in
`.superpowers/brainstorm/` (gitignored): `inline-fill.html` (variant A chosen),
`save-generate.html` (variant A chosen), `popup.html`.

## Intent

The user likes the Psono browser extension: a small icon inside the username and password
fields opens a list of matching logins below the field. The pain point with Psono is that this
list cannot be reached with the keyboard; the mouse is always needed. Oxkey's extension does the
same job, but the keyboard is the primary way to use it.

The first version gets its data from the running Oxkey Mac app over native messaging. The vault
stays decrypted only in the app (Rust core); the browser never holds the whole vault and the
master password is never typed into the browser. This was chosen over a WASM core with a local
`.kdbx` because the user uses Chromium browsers and Firefox equally, and Firefox has no persistent
file access; it also keeps a single writer for the `.kdbx` file and reuses the app's Touch ID and
auto-lock.

The self-hosted server with a WASM core in the extension (`docs/ROADMAP.md`, "Self-hosted sync
server + browser extension") stays on the roadmap as a later, separate project. This version
prepares for it only by keeping the extension's data access behind one small request protocol
(see "Protocol") that a server/WASM source can answer later without changing the UI.

## Goals

1. **Fill logins from the page.** Oxkey icon at the right edge of detected username and password
   fields. Clicking it, or pressing the extension's keyboard shortcut while such a field has focus,
   opens a dropdown directly below the field (mockup variant A) with the entries that match the
   page. Keyboard focus moves into the dropdown at once: Up/Down select, Enter fills username and
   password, Esc closes and returns focus to the field. No typing/filtering in the dropdown; search
   lives in the toolbar popup.
2. **Fill one-time codes.** On detected one-time-code fields the same icon and shortcut show the
   current TOTP code of matching entries with the seconds left; Enter fills it (also into split
   inputs with one digit per box). After a login was filled in a tab, that entry is ranked first on
   the following code page of the same tab, so the shortcut plus Enter is enough.
3. **Save and update logins.** After a form with credentials is submitted, a card appears at the
   top right of the page (mockup variant A): "Save login for <host>?" for an unknown login, "Update
   password?" when the username is known but the password differs (the old password goes into the
   entry history, as the core already does). The card takes focus: Enter saves, Esc postpones,
   "Never here" stops asking for that host. The card survives the navigation that usually follows a
   submit and stays until the user decides. Group is selectable, defaulting to the root group.
4. **Generate passwords.** On new-password fields (`autocomplete="new-password"`, signup and
   change-password forms) the dropdown offers "Use strong password" and "Use passphrase" (with a
   preview) plus "Options…". Enter fills every new-password field of the form (password and
   confirmation) and **immediately** saves the entry (title and URL from the page, username from the
   form if present), without waiting for the submit. Agreed trade-off: an abandoned signup leaves an
   entry the user deletes by hand. A signup form that gives no hint is marked by hand: the popup's
   dice button and a right click on the toolbar icon ("New password for this page") send
   `generate-here` to the tab's top frame, which treats the focused password field (else the first)
   and the other password fields of its form as new-password fields until the page reloads and
   opens this dropdown; without a password field the popup's dice button opens its new entry form with a generated password instead. Generator settings are the Mac app's (`generator.*` in
   UserDefaults, `PasswordGeneratorView.swift`).
5. **Toolbar popup** (mockup `popup.html`). Opens with the toolbar icon or its own shortcut, focus
   in the search field. Shows entries for the current tab first, then recently used ones; typing
   searches the whole vault (`Vault::search`). Enter fills the selected entry into the current tab;
   Cmd+B / Cmd+C / Cmd+T copy username / password / TOTP code. A "+" button opens a "New entry"
   form: title and URL prefilled from the tab, a generated password (re-roll possible), username,
   group; Cmd+Enter saves. A status line at the bottom shows the source ("Oxkey (Mac) · <database
   name>") and the lock state; this is where a source switch and server login go later. No
   non-functional server UI now.
6. **Locked app.** The app does not have to stay unlocked. If it is locked when the extension needs
   data, the dropdown/popup shows "Oxkey is locked", the app asks for Touch ID (same path as
   `QuickSearch.toggle()`: Touch ID first, else bring up the main window), and the list appears
   after unlock. The app's auto-lock rules apply unchanged; on lock the extension is told and
   drops everything it shows. If the app is not running, the native host launches it.
7. **Browsers.** Brave, Helium, ungoogled-Chromium and Firefox are the user's browsers and must
   work. Chrome, Vivaldi, Arc and Edge come for free with the same Chromium build if their
   native-messaging folder exists.
8. **Passkey sign-in (added later).** A MAIN-world content script replaces
   `navigator.credentials.get` for user-initiated, top-frame, non-conditional requests; the
   relay sends `webauthn-get` to the background, which asks the app (`passkey_list`, then
   `passkey_assert` with `url`, `rp_id`, `allow_ids`, `entry_id`, `client_data_hash`; with several
   passkeys the background shows a card in the top frame (`ui/passkey.html` in the save card's
   slot, claimed over a port with a random token, pointer clicks verified like the card's;
   removing it cancels) and names the chosen entry). The site is the sender's
   URL; the core checks the rpId against it. The app asks Touch ID per assertion and returns
   authenticator data and signature; the private key never leaves the app. No match, locked or
   declined: the page gets the browser's own `get`; a user's "no" (Touch ID or picker) gives the
   page `NotAllowedError` instead. `create` works the same way (`webauthn-create`,
   `passkey_create`; only for sites that accept ES256, attestation `none`, new entry in the root
   group); an `excludeCredentials` match gives the page `InvalidStateError`.
9. **Personal distribution.** No store listing. Chromium: load unpacked in developer mode, with a
   fixed extension ID via the manifest `key`. Firefox: signed by Mozilla as an "unlisted" add-on and
   installed from the resulting `.xpi`.

## Non-goals (this version)

- Server source, WASM core, multi-user, sharing.
- Credit cards, identities, attachments. (Passkeys: see constraint 8.)
- Safari, Windows, Linux, the KeePassXC-Browser protocol, store publishing.
- Filling into cross-origin iframes (only frames whose origin matches the entry).
- Editing or deleting existing entries in the extension (beyond "update password" from goal 3).

## Anti-goals

- Anything that needs the mouse. Every flow above must work with the keyboard alone.
- Filling without a user action (no fill on page load, no auto-submit). Pages can fake fields.
- Sending the whole vault, or passwords the user did not ask for, to the browser.
- A dropdown a page script can read, restyle, cover or click for the user.

## Architecture

```
page ── content script ──┐                   ┌── Oxkey.app (VaultSession, Rust core)
        (field icon,     │ runtime messages  │      BrowserBridge: socket server,
         fill, detect)   ├── background ─────┤      pairing, request handlers
dropdown/card iframe ────┤   (service worker │
toolbar popup ───────────┘    / event page)  │ native messaging (stdio)
                                             └── oxkey-native-host (relay) ── unix socket
```

### Extension (`extension/`)

- One codebase for Chromium and Firefox, MV3, `chrome.*`/`browser.*` promise APIs, no polyfill
  (it is MPL-2.0). Two manifests (Chromium: `background.service_worker`, `key`; Firefox:
  `background.scripts`, `browser_specific_settings.gecko.id`). `make extension` writes
  `target/extension/chromium/` and `target/extension/firefox/` (plus a zip for Mozilla signing).
- **Content script:** detects login, new-password and one-time-code fields (including fields in
  open shadow roots), draws the field icon in a closed shadow root, opens the dropdown, fills
  values and watches submits. Filling uses the native `HTMLInputElement` value setter and
  dispatches `input` and `change` (`bubbles`, `composed`) so React/Vue notice it.
- **Dropdown and save card** are extension pages in an iframe (`web_accessible_resources`,
  `use_dynamic_url` on Chromium), shown in the top layer. The page cannot read or script them.
  Clickjacking defences (DEF CON 33, 2025, "DOM-based extension clickjacking"): accept only
  `isTrusted` input inside the iframe, check that the iframe is visible and on top
  (`elementsFromPoint`, opacity of the iframe and of `html`/`body`) before acting on a click, and
  close on suspicious style changes. Keyboard actions are the main path anyway.
- **Messaging:** fill data travels background → content script of that tab and frame only, never
  through `window.postMessage`. The background takes the page URL from `sender.tab`/`sender.url`
  (browser-provided), not from the content script's payload.
- **Background:** owns the native port and reconnects on disconnect; it must survive being
  suspended (Chrome service worker, Firefox event page): per-tab state (last filled entry, pending
  save) lives in `storage.session`, nothing secret is kept longer than a request needs.
- **Shortcuts** (`commands`): one for "open dropdown at the focused field", one for the toolbar
  popup (`_execute_action`). Defaults to be picked so they do not collide with Brave, Firefox or
  Helium built-ins; users can remap them in each browser's shortcut settings.
- "Never here" hosts are stored in `storage.local`.

### Native host (`oxkey-native-host`)

Small command-line target inside the app bundle (`Contents/MacOS/`), signed with the app's team.
It relays length-prefixed JSON frames between stdin/stdout and the app's unix socket, passing the
caller origin from argv along. If the socket is missing it launches the app
(`NSWorkspace`/`open -b`) and retries with a timeout. No vault logic.

### Mac app (`BrowserBridge`)

- **Setting "Browser integration"** (off by default). Turning it on writes the host manifest
  (`allowed_origins` with the fixed Chromium ID, `allowed_extensions` with the Firefox ID, absolute
  path to the host in the current bundle) into every existing `NativeMessagingHosts` folder of the
  known browsers (Brave `BraveSoftware/Brave-Browser`, Helium `net.imput.helium`, Chromium,
  Mozilla, Google Chrome, Vivaldi, `Arc/User Data`, Microsoft Edge, all under
  `~/Library/Application Support/`). Rewritten on launch if the bundle moved; removed when turned
  off.
- **Socket:** in a 0700 directory in the app's Application Support folder.
- **Pairing:** the first time an extension instance connects, the app shows "Pair <browser>?"
  with a short code that the extension also displays; on approval both sides keep a random shared
  secret (app: keychain; extension: `storage.local`). Every later connection proves it with an
  HMAC challenge. Paired browsers are listed in Settings and can be removed. Threat model: this
  stops other local programs and unknown extensions from silently reading the vault through the
  host; it does not protect against malware already running as the user (which can read the browser
  profile or log keys), and does not try to.
- **Handlers** call `VaultSession`/`Vault` on the main actor, like the UI does. Edits go through
  `mutate {}` so tree reload, dirty state and auto-save behave exactly as for UI edits.
- **Copy** requests use the app's existing `Clipboard` (concealed type, cleared after 30 s), not the
  browser clipboard.
- "Recently used" in the popup: an in-memory list in the app of entries filled or copied through
  the browser, cleared on lock. (The core has no access-time API.)

## Protocol

JSON request/response over the native port, each request with an `id`; the app can also push
events. This set is the seam a later server/WASM source implements as well.

| Request | Returns | Notes |
|---|---|---|
| `hello` / `pair` | state, database name, paired? | pairing and challenge |
| `status` | `locked` / `unlocked`, database name | pushed as event on change |
| `unlock` | status | triggers Touch ID / main window in the app |
| `entries_for_url(url)` | `EntrySummary[]` (+ has TOTP) | `Vault::entries_for_url`, host + port |
| `search(query)` / `recent()` | `EntrySummary[]` | `Vault::search` |
| `credentials(entry_id, url)` | username, password | only on a fill action |
| `totp(entry_id)` | code, remaining seconds | `totp()` in `core/src/totp.rs` |
| `copy(entry_id, field)` | ok | app clipboard |
| `generate(kind)` | password | app's generator settings |
| `groups()` | group tree | for save card and new-entry form |
| `save_login(url, username, password, group_id?, entry_id?)` | `created` / `updated` / `unchanged` | create or update with history; `entry_id` targets a known entry |
| `add_login_url(entry_id, url, username, password)` | `updated` / `unchanged` | adds the page's origin to an entry of another site; only with that entry's own username and password. `check_login` offers it as `new` with `candidates` |

`EntrySummary` never carries a password. Matching (which entries belong to a URL, whether a
submitted login is new, changed or unchanged) belongs in the core: add a core function for the
save/update decision next to `entries_for_url` (`core/src/autofill.rs`), with tests, so the server
source can reuse it.

## Constraints

- Clean-room and MIT rules from `CLAUDE.md` apply. Do not read KeePassXC-Browser, Strongbox or other
  GPL code; official browser docs and permissive sources are fine. No MPL dependencies in the
  extension.
- Format, crypto and matching logic stay in `core/`. DOM heuristics (field detection) live in the
  extension; they are browser-specific and move nowhere else.
- CI runs the core on Linux only; the core change must stay platform-neutral.
- The app runs without App Sandbox; the bridge must not depend on sandbox-only APIs.

## Testing

- Core: integration tests for the save/update decision.
- App: `BrowserBridge` request handlers against real temp databases (pattern of
  `apps/macos/OxkeyTests/`), without the socket; plus framing tests for the host relay.
- Extension: field detection (login, new-password, one-time-code including split inputs, exclusion
  of zip/card/phone/captcha fields) and the fill routine, as `node --test` tests against HTML
  fixtures with a DOM library as dev-only dependency (permissive license).
- Manual check in Brave, Helium, ungoogled-Chromium and Firefox on a few real login, signup and 2FA
  pages, keyboard only.

## Visual design

The mockups are wireframes for layout and behaviour only. The final look (colours, type, icon,
light/dark, motion) is designed together with the user during implementation, using the
`impeccable`, `hallmark` and `ui-ux-pro-max` skills. It should feel like part of the Oxkey Mac app.

## Decisions from the design review

- **Generated entry, then submit.** The background remembers, per tab, the id of the entry that
  goal 4 just created. If a later submit in that tab carries the same password, the extension
  updates that entry (username) with `save_login(..., entry_id)` and shows no card. No second
  entry.
- **App locked while generating:** the fill waits for the unlock (the password comes from the
  app anyway).
- **Pending save.** The submitted login waits in `storage.session` (memory only, extension only,
  cleared when the browser quits) and expires after 30 minutes. Esc hides the card; the pending
  login stays reachable in the toolbar popup until it expires.
- **Connection lifecycle.** The background connects to the host only on a user action (field icon,
  shortcut, popup, save card). Browser start and page loads never launch or unlock the app. The
  field icon shows on every detected field without asking the app.
- **Submit while the app is locked or not running** (user's choice): no card on the page. The
  login waits in the toolbar popup (counter on the toolbar icon) until the user saves it there
  (unlock with Touch ID, then the new/changed/unchanged check) or it expires. The card from goal 3
  appears only when the app is unlocked at submit time.
- **Popup fill for a different domain** (user's choice): when the selected entry's host does not
  match the tab, the popup asks once ("Belongs to X, fill on Y anyway?"); Enter confirms. Entries
  without a URL ask the same way. The app's `credentials` handler enforces the host match unless
  the request carries this explicit confirmation from the popup.
- **Generate on a change-password form** (user's choice): generating still creates a new entry at
  once (goal 4). After the submit, the card asks "Update the existing entry for <host>?"; on yes the
  new password moves into the existing entry (old one into its history) and the just-created entry
  is deleted; on no both stay.
- **Ports are part of the site** (user's requirement, important). Today `url_host` in
  `core/src/autofill.rs` drops the port, so `host.ts.net:5005` and
  `host.ts.net:4005` count as the same site. The core changes to match on host
  **and** port:
  - The effective port is the explicit port, else the scheme default (http 80, https 443); a bare
    domain without scheme and port counts as default.
  - An entry with a non-default port matches only pages with exactly that port (`:5005` never
    fills on `:4005` or on the plain host).
  - An entry without a port (or with a default port) matches only pages on a default port, so it
    does not fill on `:5005` either.
  - The parent-domain rule stays, with the port compared as above (`example.com:8443` fits
    `login.example.com:8443`). IPs and single labels still only fit themselves, port included.
  - The same rule applies to every caller: browser lookups, the save/update decision, and the
    macOS AutoFill extension (`entries_for_url`, `credential_identities`: the identity's host
    carries the port when it is not default). Titles and URLs prefilled for new entries keep the
    port (`https://host:5005`).
  - Tests in the core cover both ts.net ports, default vs explicit `:443`, IPv6 with port, and the
    parent-domain case with a port.
- **Ambiguous update target.** Entries for the exact host rank before parent-domain entries. If
  several entries still match the submitted username, the save card lets the user pick one.
- **Plain http.** On an `http://` page, matching entries are still offered, but the dropdown shows a
  warning line; nothing changes in `url_host`.
- **"Options…"** in the generator dropdown opens the Mac app's password generator; no options UI
  in the extension.
- **Roadmap.** The "Browser" section of `docs/ROADMAP.md` gets this extension (via the Mac app) as
  its item; the WASM/server extension stays as the later item in "Self-hosted sync server".

## Calls made by me (Claude), not by the user

- Root group as default target for new entries.
- Plain JavaScript without a bundler; `node --test` for tests.
- Pairing with a shared secret and HMAC challenge; no code-signature check of the socket peer,
  because any local process could start the genuine signed host anyway, so the pairing secret is the
  real gate.
- Browser integration off by default, enabled in Settings.
- Copy goes through the app clipboard.
- "Recently used" kept in app memory only.
- "Never here" stored in the extension.

## Left to the builder

- Exact default shortcuts, after checking the four browsers' built-ins.
- Socket path, frame size handling, reconnect and timeout values.
- Field-detection heuristics in detail.
- Firefox signing flow (Mozilla web form or a CLI).
- Split into tasks and order.
