package dev.oxkey.session

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.core.content.edit
import androidx.core.net.toUri

/** The key file is remembered but cannot be read (deleted, access revoked, provider gone). */
class KeyFileMissing(cause: Throwable? = null) : Exception("Key file not found", cause)

/**
 * Remembers which key file (a `content://` URI, never its bytes) unlocked each database Oxkey has opened, so
 * the app and Autofill can read it again. Set after a successful unlock: a key file the user picked but that
 * did not open the database is not kept, and unlocking without one forgets it.
 */
class KeyFileStore(private val context: Context) {
    private val prefs = context.getSharedPreferences("oxkey-keyfile", Context.MODE_PRIVATE)

    init {
        migrateSingleEntry()
    }

    /** [passwordless]: the database opened with the key file alone. */
    fun remember(database: Uri, keyFile: Uri?, passwordless: Boolean) {
        if (keyFile == null) return forget(database)
        runCatching {
            context.contentResolver.takePersistableUriPermission(keyFile, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        prefs.edit {
            putString(fileKey(database), keyFile.toString())
            putBoolean(passwordlessKey(database), passwordless)
        }
    }

    fun forget(database: Uri) = prefs.edit {
        remove(fileKey(database))
        remove(passwordlessKey(database))
    }

    /** Whether a key file is remembered for [database]. */
    fun has(database: Uri): Boolean = uri(database) != null

    /** Whether [database] opens with the key file alone. */
    fun passwordless(database: Uri): Boolean = has(database) && prefs.getBoolean(passwordlessKey(database), false)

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

    private fun uri(database: Uri): Uri? = prefs.getString(fileKey(database), null)?.toUri()

    private fun fileKey(database: Uri) = "file|$database"

    private fun passwordlessKey(database: Uri) = "passwordless|$database"

    // Earlier versions kept one entry for the last database only; it moves over once.
    private fun migrateSingleEntry() {
        val database = prefs.getString(LEGACY_DATABASE, null) ?: return
        val keyFile = prefs.getString(LEGACY_KEY_FILE, null)
        val passwordless = prefs.getBoolean(LEGACY_PASSWORDLESS, false)
        prefs.edit {
            if (keyFile != null) {
                putString("file|$database", keyFile)
                putBoolean("passwordless|$database", passwordless)
            }
            remove(LEGACY_DATABASE)
            remove(LEGACY_KEY_FILE)
            remove(LEGACY_PASSWORDLESS)
        }
    }

    private companion object {
        const val LEGACY_DATABASE = "database"
        const val LEGACY_KEY_FILE = "key-file"
        const val LEGACY_PASSWORDLESS = "passwordless"
    }
}
