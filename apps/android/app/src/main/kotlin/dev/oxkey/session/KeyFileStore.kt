package dev.oxkey.session

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.edit
import androidx.core.net.toUri

/** The key file is remembered but cannot be read (deleted, access revoked, provider gone). */
class KeyFileMissing(cause: Throwable? = null) : Exception("Key file not found", cause)

/**
 * Remembers which key file (a `content://` URI, never its bytes) unlocked the remembered database, so
 * Autofill can read it again. Set after a successful unlock: a key file the user picked but that did not
 * open the database is not kept, and unlocking without one forgets it.
 */
class KeyFileStore(private val context: Context) {
    private val prefs = context.getSharedPreferences("oxkey-keyfile", Context.MODE_PRIVATE)

    /** [passwordless]: the database opened with the key file alone. */
    fun remember(database: Uri, keyFile: Uri?, passwordless: Boolean) {
        if (keyFile == null) return forget()
        runCatching {
            context.contentResolver.takePersistableUriPermission(keyFile, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        prefs.edit {
            putString(DATABASE, database.toString())
            putString(KEY_FILE, keyFile.toString())
            putBoolean(PASSWORDLESS, passwordless)
        }
    }

    fun forget() = prefs.edit { clear() }

    /** Whether a key file is remembered for [database]. */
    fun has(database: Uri): Boolean = uri(database) != null

    /** Whether [database] opens with the key file alone. */
    fun passwordless(database: Uri): Boolean = has(database) && prefs.getBoolean(PASSWORDLESS, false)

    /** The key file's bytes, or null when none is remembered for [database]. Throws [KeyFileMissing]. Wipe the result after use. */
    fun read(database: Uri): ByteArray? {
        val uri = uri(database) ?: return null
        return try {
            context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: throw KeyFileMissing()
        } catch (e: KeyFileMissing) {
            throw e
        } catch (e: Exception) {
            throw KeyFileMissing(e)
        }
    }

    /** The remembered key file of [database], or null. */
    fun keyFileUri(database: Uri): Uri? = uri(database)

    private fun uri(database: Uri): Uri? =
        if (prefs.getString(DATABASE, null) == database.toString()) prefs.getString(KEY_FILE, null)?.toUri() else null

    private companion object {
        const val DATABASE = "database"
        const val KEY_FILE = "key-file"
        const val PASSWORDLESS = "passwordless"
    }
}
