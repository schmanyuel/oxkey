# Not planned

Ideas that were on the roadmap and are parked on purpose. Not scheduled; revisit only if the need comes back.

## AutoFill: key file databases and one-time codes

The AutoFill extension (`apps/macos/OxkeyAutoFill/`) is an opt-in build (`OXKEY_AUTOFILL=1`) and needs a paid Developer Program team.

- **Key file databases.** The sandboxed extension unlocks the shared encrypted copy with `Vault::open_bytes`, using the password from the Touch ID keychain item. That item stores only the key file's *path*, which the extension cannot read. The core already accepts key file bytes (`open_bytes(..., keyfile)`); what is missing is getting the bytes to the extension. Storing them in the Touch ID keychain item would be acceptable; a copy in the app group container would weaken the key file as a separate factor.
- **One-time codes** (macOS 15 `prepareOneTimeCodeCredentialList`).
