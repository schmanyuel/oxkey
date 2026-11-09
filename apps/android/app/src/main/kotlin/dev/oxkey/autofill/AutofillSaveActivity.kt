package dev.oxkey.autofill

import android.app.Activity
import android.net.Uri
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import dev.oxkey.session.BiometricVault
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.VaultSession
import dev.oxkey.session.KeyFileStore
import dev.oxkey.session.message
import dev.oxkey.ui.theme.OxkeyTheme
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.oxkey_core.EntrySummary
import uniffi.oxkey_core.LoginSaved
import uniffi.oxkey_core.VaultException

/**
 * Saves a login that was submitted in the app behind it (see [OxAutofillService.onSaveRequest]): unlock with the
 * fingerprint or master password, ask the core whether the login is new, changed or known, let the user confirm,
 * and write it through [VaultSession], i.e. the same guarded save as every other edit. It is a see-through
 * window with a bottom sheet ([SaveSheet]). The login arrives through [SaveHandoff], is only held here and is
 * gone with the activity; the vault is closed with it. Not exported: only the service's PendingIntent starts it.
 * `FLAG_SECURE` keeps the screen out of screenshots and the recents preview.
 */
class AutofillSaveActivity : FragmentActivity() {
    private var ui by mutableStateOf<SaveUi>(SaveUi.Unlock())
    private var capture: LoginCapture? = null
    private lateinit var label: String // the site, or the app's name
    private var closing = false
    private var saving = false
    private var finished = false
    private val sheet = MutableTransitionState(false)
    private val biometric by lazy { BiometricVault(applicationContext) }
    private val keyFiles by lazy { KeyFileStore(applicationContext) }
    private lateinit var database: Uri
    private val session by viewModels<VaultSession> {
        viewModelFactory { initializer { VaultSession(DatabaseStore(applicationContext)) } }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        // after a restart of the process the login is gone (it is never saved anywhere); nothing to offer
        val taken = if (savedInstanceState == null) SaveHandoff.take(intent.getStringExtra(EXTRA_TOKEN)) else null
        if (taken == null || session.databaseKey.value == null) {
            setResult(Activity.RESULT_CANCELED)
            finish()
            return
        }
        // a database that needs a key file opens with the remembered one, like for a fill
        database = DatabaseStore(applicationContext).lastUri() ?: run {
            setResult(Activity.RESULT_CANCELED)
            finish()
            return
        }
        keyFiles.keyFileUri(database)?.let(session::chooseKeyFile)
        capture = taken
        // the app names itself, so the package name is shown too: a look-alike name is not enough to be trusted
        label = taken.domain ?: taken.app!!.let { pkg -> appLabel(pkg).let { if (it == pkg) pkg else "$it ($pkg)" } }
        setContent {
            OxkeyTheme {
                SaveSheet(
                    label = label,
                    ui = ui,
                    visible = sheet,
                    fingerprint = canUseFingerprint(),
                    keyFileOnly = keyFiles.passwordless(database),
                    onPassword = ::unlock,
                    onFingerprint = ::askFingerprint,
                    onSave = { save(null) },
                    onUpdate = { save(it) },
                    onCancel = ::cancel,
                )
            }
        }
        sheet.targetState = true
        if (canUseFingerprint()) askFingerprint()
    }

    private fun key() = session.databaseKey.value.orEmpty()

    private fun canUseFingerprint() = biometric.isAvailable() && biometric.hasSecret(key())

    private fun askFingerprint() {
        biometric.readSecret(key(), this) { result ->
            result.onSuccess { unlock(it) }.onFailure {
                if (it is BiometricVault.Invalidated) {
                    biometric.forget(key())
                    ui = SaveUi.Unlock(AuthUi.Password(it.message))
                }
                // cancelled: stay on the password field
            }
        }
    }

    // A database that opens with its key file alone has no password to ask: the device's own lock is the check.
    private fun unlock(password: String) {
        // a late fingerprint result must not unlock again once the sheet moved on
        if (capture == null || finished || (ui as? SaveUi.Unlock)?.state?.busy != false) return
        if (!keyFiles.passwordless(database)) return open(password)
        ui = SaveUi.Unlock(AuthUi.Password(busy = true))
        biometric.confirmDevice(this, "Unlock Oxkey to save") { result ->
            result.onSuccess { open(password) }.onFailure {
                ui = SaveUi.Unlock(AuthUi.Password(if (it is BiometricVault.NoScreenLock) it.message else null))
            }
        }
    }

    private fun open(password: String) {
        val login = capture ?: return
        if (finished) return
        ui = SaveUi.Unlock(AuthUi.Password(busy = true))
        session.unlock(
            password,
            onFailed = { e ->
                ui = SaveUi.Unlock(
                    AuthUi.Password(
                        unlockMessage(e, keyFiles.has(database)),
                    ),
                )
            },
            onUnlocked = { lifecycleScope.launch { review(login) } },
        )
    }

    // what the core says about the login decides what the sheet asks
    private suspend fun review(login: LoginCapture) {
        val step = try {
            stepFor(withContext(Dispatchers.Default) { session.checkLogin(login.url, login.username, login.password) })
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            ui = SaveUi.Message(message(e))
            return
        }
        when {
            step is SaveStep.Nothing -> cancel()
            !session.canEdit.value -> ui = SaveUi.Message("This database is read-only, so the login can't be saved.")
            else -> ui = SaveUi.Confirm(step, login.username)
        }
    }

    private fun save(update: EntrySummary?) {
        val login = capture ?: return
        val confirm = ui as? SaveUi.Confirm ?: return
        if (saving || finished) return
        saving = true
        ui = confirm.copy(busy = true, error = null)
        lifecycleScope.launch {
            try {
                // a new entry of an app is titled with the app's name, of a site by the core (the site)
                // not cancellable: leaving the screen must not stop a write halfway
                val saved = withContext(NonCancellable) {
                    session.saveLogin(loginDraft(login, update?.id, title = login.app?.let(::appLabel)))
                }
                finished = true
                ui = if (saved is LoginSaved.Updated) SaveUi.Done("Password updated", label) else SaveUi.Done("Login saved", label)
                delay(CONFIRM_MS)
                close()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                // the edit may be in the open vault but not in the file: ending here drops it, a retry would double it
                finished = true
                ui = SaveUi.Message("Could not save: ${message(e)}")
            } finally {
                saving = false
            }
        }
    }

    private fun cancel() {
        if (saving) return // the write finishes first
        finished = true
        setResult(Activity.RESULT_CANCELED)
        lifecycleScope.launch { close() }
    }

    private suspend fun close() {
        if (closing) return
        closing = true
        sheet.targetState = false
        delay(EXIT_MS)
        finish()
    }

    // The confirmation holds a password: leaving the screen ends the request.
    override fun onStop() {
        if (!saving && !finished) cancel()
        super.onStop()
    }

    // the app's name for the title; the package name when the system does not tell (or the app is hidden from us)
    private fun appLabel(packageName: String): String = try {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(packageName, 0)).toString()
    } catch (e: Exception) {
        packageName
    }

    companion object {
        const val EXTRA_TOKEN = "dev.oxkey.autofill.SAVE_TOKEN"
        private const val CONFIRM_MS = 650L
        private const val EXIT_MS = 220L
    }
}
