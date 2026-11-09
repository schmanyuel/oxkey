package dev.oxkey.autofill

import dev.oxkey.session.KeyFileMissing
import dev.oxkey.session.message
import uniffi.oxkey_core.VaultException

/** What the autofill sheet says when opening the database failed. [hadKeyFile]: a remembered key file was used. */
internal fun unlockMessage(error: Throwable, hadKeyFile: Boolean): String = when {
    error is KeyFileMissing -> "Key file not found. Open Oxkey and pick it again."
    error is VaultException.WrongCredentials && hadKeyFile -> "Wrong password or key file."
    error is VaultException.WrongCredentials ->
        "Wrong password. If this database needs a key file, open Oxkey and unlock it once with the key file."
    else -> message(error)
}
