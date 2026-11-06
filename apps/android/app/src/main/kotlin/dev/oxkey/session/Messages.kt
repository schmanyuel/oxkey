package dev.oxkey.session

import uniffi.oxkey_core.VaultException

/** User-facing text for a core error. Same wording as the Mac app (`VaultSession.message(for:)`). */
fun message(error: Throwable): String = when (error) {
    is VaultException.WrongCredentials -> "Wrong password or key file"
    is VaultException.InvalidFile -> "Not a valid KeePass database"
    is VaultException.Io -> "Could not read or write the file: ${error.detail}"
    is VaultException.NotFound -> "The item no longer exists."
    is VaultException.InvalidOperation -> error.detail
    is VaultException.ChangedOnDisk -> "The file changed on disk since it was opened."
    else -> error.localizedMessage ?: "Something went wrong."
}
