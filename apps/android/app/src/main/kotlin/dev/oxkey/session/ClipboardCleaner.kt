package dev.oxkey.session

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.os.SystemClock

/**
 * Copies secrets flagged as sensitive (hidden from clipboard previews) and clears them after
 * [timeoutMillis], unless something else was copied meanwhile. Call on the main thread.
 */
class ClipboardCleaner(context: Context, private val timeoutMillis: Long = 30_000) {
    private val clipboard = context.getSystemService(ClipboardManager::class.java)
    private val handler = Handler(Looper.getMainLooper())
    private var pending: Runnable? = null
    private var ignoreChangesUntil = 0L
    private var changedByOthers = false

    // Apps in the background may not read the clipboard, but they are told when it changes.
    private val listener = ClipboardManager.OnPrimaryClipChangedListener {
        // our own copy is reported too, maybe more than once, and a moment late
        if (SystemClock.uptimeMillis() > ignoreChangesUntil) changedByOthers = true
    }

    init {
        clipboard.addPrimaryClipChangedListener(listener)
    }

    fun copySensitive(label: String, text: String) {
        pending?.let(handler::removeCallbacks)
        changedByOthers = false
        ignoreChangesUntil = SystemClock.uptimeMillis() + OWN_CHANGE_WINDOW_MILLIS
        val clip = ClipData.newPlainText(label, text)
        clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
        clipboard.setPrimaryClip(clip)
        val clear = Runnable { clearNow() }
        pending = clear
        handler.postDelayed(clear, timeoutMillis)
    }

    /** Clears what this cleaner copied, if it is still on the clipboard. Used when the vault locks. */
    fun clearNow() {
        pending?.let(handler::removeCallbacks)
        if (pending != null && !changedByOthers) clipboard.clearPrimaryClip()
        pending = null
    }

    private companion object {
        const val OWN_CHANGE_WINDOW_MILLIS = 100L
    }

    fun close() {
        pending?.let(handler::removeCallbacks)
        pending = null
        clipboard.removePrimaryClipChangedListener(listener)
    }
}
