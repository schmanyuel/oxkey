package dev.oxkey.session

import android.os.Handler
import android.os.Looper
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner

/**
 * Locks the vault [delayMillis] after the app went to the background, and at once when the
 * screen turns off. Coming back first cancels the timer. Create and use on the main thread.
 */
class AutoLock(
    private val session: VaultSession,
    owner: LifecycleOwner = ProcessLifecycleOwner.get(),
    private val delayMillis: Long = 30_000,
) : DefaultLifecycleObserver {
    private val handler = Handler(Looper.getMainLooper())
    private val lock = Runnable { session.lock() }

    init {
        owner.lifecycle.addObserver(this)
    }

    override fun onStart(owner: LifecycleOwner) {
        handler.removeCallbacks(lock)
    }

    override fun onStop(owner: LifecycleOwner) {
        handler.postDelayed(lock, delayMillis)
    }

    /** Called when the screen turned off or the device locked. */
    fun onScreenOff() {
        handler.removeCallbacks(lock)
        session.lock()
    }
}
