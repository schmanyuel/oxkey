# Android Autofill service

Goal: Oxkey fills username and password into login forms of websites in browsers, through Android's
`AutofillService`. Same trust model as the Mac extension: nothing unlocked lives in the service.

## Flow

1. The system calls `OxAutofillService.onFillRequest` when the user taps a login field.
2. The service parses the `AssistStructure` into `FieldNode`s (`FormParser`, pure Kotlin) and finds the
   username and password field and the `webDomain`. It touches no vault. No form, no web domain,
   no remembered database, or a requesting app that is not a trusted browser: `onSuccess(null)`.
3. Otherwise it answers with one dataset, "Autofill with Oxkey", that needs authentication
   (`Dataset.setAuthentication`). Entry titles are never shown while locked.
4. Tapping it opens `AutofillAuthActivity` (in the client app's task, `FLAG_SECURE`): a fingerprint prompt
   (`BiometricVault.readSecret`) or the master password. It opens a private copy of the remembered database
   (`Vault.openBytes`), asks the core for `entries_for_url(webDomain)`, lets the user pick if there are
   several, and returns a `Dataset` with the values. The vault is closed again when the activity finishes.

## Trust

Any app can set `webDomain` on its own views. So web logins are offered only when the requesting package is
in `TrustedBrowsers` (package plus signing certificate SHA-256, from Google's privileged-apps list that
Credential Manager uses to trust apps to state a web origin). The check uses the installed package's
signing certificates, not only its name.

Also checked (security review): the username and password field must belong to one page, with a valid host as
domain (an iframe of another site gets nothing); a page that reports `http` gets nothing (Android 14+ reports
the scheme; on older versions an http page cannot be told from https, a known limit); a login that matches only
a parent domain of the page is shown in a list before it is filled; the vault is opened, matched and closed in
one step, and leaving the list cancels the request. The service must be able to see browsers (`<queries>` for
https VIEW intents in the manifest), otherwise the signature check cannot read them (Android 11+).

## Parts

| File (`dev.oxkey.autofill`) | Job |
|---|---|
| `FormParser.kt` | `FieldNode` list to `LoginForm` (hints, input type, HTML attributes, nearest field before the password) |
| `TrustedBrowsers.kt` | generated allowlist and the `isTrusted(package, certs)` rule |
| `OxAutofillService.kt` | builds the request-time response, `onSaveRequest` does nothing |
| `AutofillAuthActivity.kt` | unlock, pick, return the dataset; a see-through window (`Theme.Oxkey.Sheet`) |
| `AutofillSheet.kt` | the Compose UI: scrim, bottom sheet that slides in and out, unlock, list, confirmation |
| `AutofillVault.kt` | open a copy and list matches for a domain (testable without UI) |

Manifest: service with `BIND_AUTOFILL_SERVICE`, `xml/autofill_service.xml`, the auth activity (not exported).

## Look

The dropdown row (`autofill_item.xml`, a `RemoteViews` the system inflates) is the Oxkey tile (`ic_oxkey_tile`), a title and a
second line; text colours follow the system popup's theme. The unlock step is a bottom sheet over the app being filled
instead of a full-screen window: dim scrim (tap cancels), slide in with an exponential ease-out, a check and a haptic
when the login was chosen, slide out, then the system fills the form.

## Saving a login

`onFillRequest` attaches a `SaveInfo` (same trust rules as filling). After a submit the system calls `onSaveRequest`, which
reads the login (`captureLogin`: web page in a trusted browser, or the app's package) and answers with an `IntentSender` to
`AutofillSaveActivity`. The password never goes into an Intent: `SaveHandoff` keeps it in memory under a random token for
120 s. The sheet unlocks like a fill, asks the core (`check_login`) and offers "Save login" or "Update password?"; the write
goes through `VaultSession.saveLogin`, the app's guarded save. Skipped: sign-up and change-password forms, a trusted browser
that names no site. The sheet shows the package name of an app next to its label, since an app names itself.
Known limit: after a failed write the sheet ends instead of retrying (a retry could double the entry).

## Key file only

A database that opens with its key file alone has no password to ask, so one tap on the sheet would unlock it. Fill and save
therefore ask for the device's own lock first (`BiometricVault.confirmDevice`: fingerprint, PIN, pattern or password). Without
a screen lock it fails closed with "Set a screen lock ..." instead of filling.

## Native apps

A screen without `webDomain` is a native app: the service passes the requesting package to the auth activity, which
asks the core for `entries_for_android_app(package)`, the entries whose URL is exactly `androidapp://<package>`
(KeePassDX and Keepass2Android convention). No parent matching and no mapping list: the system sets the package
name, so an app cannot ask for another app's login. The user links an entry by typing that URL in the editor.
A screen with a `webDomain` still needs a trusted browser, so a WebView in some other app gets nothing.

## Non-goals (first version)

- Inline suggestions are in (keyboard chip); fill dialogs are not
  (Gboard chips), databases that need a key file (the key file is not stored), fill dialogs.
- Entering the autofill settings from inside the app; the system setting is the way for now.

## Tests

- JVM: `FormParserTest` (hints, input types, HTML, ordering, ignored and invisible nodes, domain),
  `TrustedBrowsersTest` (name alone is not enough, wrong certificate, right certificate).
- Device: `AutofillVaultTest` against the fixture database (match by domain, parent domain, no match,
  wrong password), the dataset a fill returns.
- Manual: set the service with `adb`, fill a form in Chrome (3rd-party autofill on).
