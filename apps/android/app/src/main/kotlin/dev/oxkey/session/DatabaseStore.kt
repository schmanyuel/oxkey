package dev.oxkey.session

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import androidx.core.content.edit
import androidx.core.net.toUri

/** The file was deleted or its access grant revoked, as opposed to a provider that failed for now. */
fun isGone(error: Throwable): Boolean = error is java.io.FileNotFoundException || error is SecurityException

/** Remembers the chosen database (a `content://` URI from the file picker) and reads its bytes. */
class DatabaseStore(internal val context: Context) {
    private val prefs = context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE)

    /** Keeps read and write access across restarts where the provider allows it (plain file URIs have no grant to take). */
    fun remember(uri: Uri) {
        val read = Intent.FLAG_GRANT_READ_URI_PERMISSION
        val write = Intent.FLAG_GRANT_WRITE_URI_PERMISSION
        runCatching { context.contentResolver.takePersistableUriPermission(uri, read or write) }
            .recoverCatching { context.contentResolver.takePersistableUriPermission(uri, read) }
        val recent = (listOf(uri.toString()) + saved()).distinct().take(MAX_RECENT)
        prefs.edit {
            putString(KEY, uri.toString())
            putString(RECENT, recent.joinToString("\n"))
        }
    }

    /** The remembered database, or null when it is gone or the permission was revoked. */
    fun lastUri(): Uri? {
        val uri = prefs.getString(KEY, null)?.toUri() ?: return null
        if (!readable(uri)) {
            prefs.edit { remove(KEY) }
            return null
        }
        return uri
    }

    /**
     * The databases opened before, most recent first (at most [MAX_RECENT]), the current one included. Ones that
     * are gone or whose access was revoked are dropped from the list. Reads each file, so not on the main thread.
     */
    fun recent(): List<Uri> {
        val saved = saved()
        val all = (listOfNotNull(prefs.getString(KEY, null)) + saved).distinct()
        val kept = all.filter { readable(it.toUri()) }
        if (kept != saved) prefs.edit { putString(RECENT, kept.joinToString("\n")) }
        return kept.map(String::toUri)
    }

    private fun saved(): List<String> = prefs.getString(RECENT, null)?.split('\n')?.filter(String::isNotEmpty).orEmpty()

    // an offline provider is no reason to forget a database, only a file that is gone or a revoked grant
    private fun readable(uri: Uri): Boolean = try {
        context.contentResolver.openInputStream(uri)?.use { true } ?: false
    } catch (e: Exception) {
        !isGone(e)
    }

    fun read(uri: Uri): ByteArray =
        context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
            ?: throw java.io.IOException("Cannot open $uri")

    /** The file name without `.kdbx`. */
    fun displayName(uri: Uri): String {
        val name = runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                ?.use { if (it.moveToFirst()) it.getString(0) else null }
        }.getOrNull() ?: uri.lastPathSegment ?: "Database"
        return name.removeSuffix(".kdbx")
    }

    private companion object {
        const val KEY = "last-uri"
        const val RECENT = "recent"
        const val MAX_RECENT = 8
    }
}
