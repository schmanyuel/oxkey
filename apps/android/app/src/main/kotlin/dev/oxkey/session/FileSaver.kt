package dev.oxkey.session

import android.content.Context
import android.net.Uri
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.security.MessageDigest

fun sha256(bytes: ByteArray): String =
    MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

/**
 * Writes the database back into the picked document. Android cannot replace such a file
 * atomically, so every write is guarded: it refuses if the file changed since Oxkey last saw it,
 * keeps a private copy of the previous version, and reads the result back to check it.
 */
open class FileSaver(private val context: Context) {
    /** The file on disk is not what Oxkey last read or wrote; saving would lose that change. */
    class Conflict : IOException("The file changed outside Oxkey. Reopen it.")

    /** Plain files are always writable; a picked document needs the write grant. */
    open fun canWrite(uri: Uri): Boolean =
        uri.scheme == "file" ||
            context.contentResolver.persistedUriPermissions.any { it.uri == uri && it.isWritePermission }

    /** Replaces the file's content with [bytes]; [knownHash] is the SHA-256 of what Oxkey last saw. Returns the new hash. */
    fun write(uri: Uri, bytes: ByteArray, knownHash: String): String {
        val current = read(uri)
        if (sha256(current) != knownHash) throw Conflict()
        backupFile(uri).apply { parentFile?.mkdirs() }.writeBytes(current)

        overwrite(uri, bytes)
        val written = sha256(bytes)
        if (sha256(read(uri)) != written) {
            overwrite(uri, current)
            throw IOException("Saving failed; the previous version was restored.")
        }
        return written
    }

    private fun overwrite(uri: Uri, bytes: ByteArray) {
        val pfd = context.contentResolver.openFileDescriptor(uri, "wt") ?: throw IOException("Cannot write $uri")
        pfd.use {
            FileOutputStream(it.fileDescriptor).use { out ->
                out.write(bytes)
                out.flush()
                out.fd.sync()
            }
        }
    }

    /** The file as it is now. */
    fun read(uri: Uri): ByteArray =
        context.contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: throw IOException("Cannot read $uri")

    private fun backupFile(uri: Uri) =
        File(context.filesDir, "backups/${sha256(uri.toString().toByteArray()).take(16)}.kdbx.bak")
}
