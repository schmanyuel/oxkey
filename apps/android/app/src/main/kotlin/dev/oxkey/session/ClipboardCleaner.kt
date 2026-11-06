package dev.oxkey.session

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle

/**
 * Copies secrets flagged as sensitive (hidden from clipboard previews) and clears them after
 * [timeoutMillis], unless something else was copied meanwhile. Call on the main thread.
 */
class ClipboardCleaner(context: Context, private val timeoutMillis: Long = 30_000) {
    private val clipboard = context.getSystemService(ClipboardManager::class.java)
    private val handler = Handler(Looper.getMainLooper())
    private var pending: Runnable? = null

    // Every clip carries the time it was created. An app in the background may not read the
    // clipboard's text, but it may read this, so it tells our clip from a later one.
    private var ourClipTimestamp: Long? = null

    fun copySensitive(label: String, text: String) {
        pending?.let(handler::removeCallbacks)
        val clip = ClipData.newPlainText(label, text)
        clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
        clipboard.setPrimaryClip(clip)
        ourClipTimestamp = clipboard.primaryClipDescription?.timestamp
        val clear = Runnable { clearNow() }
        pending = clear
        handler.postDelayed(clear, timeoutMillis)
    }

    /** Clears what this cleaner copied, if it is still on the clipboard. Used when the vault locks. */
    fun clearNow() {
        pending?.let(handler::removeCallbacks)
        val ours = ourClipTimestamp
        if (pending != null && ours != null && clipboard.primaryClipDescription?.timestamp == ours) {
            clipboard.clearPrimaryClip()
        }
        pending = null
    }

    fun close() {
        pending?.let(handler::removeCallbacks)
        pending = null
    }
}
