package dev.oxkey.autofill

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.WindowManager
import android.view.autofill.AutofillId
import android.view.autofill.AutofillManager
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.IntentCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.lifecycleScope
import dev.oxkey.session.BiometricVault
import dev.oxkey.session.DatabaseStore
import dev.oxkey.ui.theme.OxkeyTheme
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.oxkey_core.EntryDetail
import uniffi.oxkey_core.EntrySummary

/** What the unlock screen shows. */
internal sealed interface AuthUi {
    data class Password(val error: String? = null, val busy: Boolean = false) : AuthUi
    /** [canBrowse]: the database has other logins to choose from by hand. */
    data class Pick(val entries: List<EntryDetail>, val canBrowse: Boolean = false) : AuthUi
    data class Message(val text: String, val canBrowse: Boolean = false) : AuthUi

    /** Every login of the database, searchable, not only the ones for this site or app. [busy] while the chosen one is read. */
    data class Browse(val entries: List<EntrySummary>, val busy: Boolean = false) : AuthUi

    /** A login was chosen: the sheet confirms it for a moment, then slides away and the system fills the form. */
    data class Done(val title: String) : AuthUi
}

/**
 * Unlocks Oxkey for one fill: fingerprint or master password, then the logins for the page's domain
 * (a list to pick from when there are several). The values go back to the system as a dataset; the
 * private copy of the vault is closed when this activity ends. It is a see-through window: the app being
 * filled stays visible behind a bottom sheet ([AutofillSheet]). Not exported: only the service's
 * PendingIntent starts it. `FLAG_SECURE` keeps the screen out of screenshots and the recents preview.
 */
class AutofillAuthActivity : FragmentActivity() {
    private var ui by mutableStateOf<AuthUi>(AuthUi.Password())
    private lateinit var database: Uri
    private lateinit var label: String // what the screen shows: the site, or the app
    private var domain: String? = null
    private var app: String? = null
    private var usernameId: AutofillId? = null
    private var passwordId: AutofillId? = null
    private var unlocking: Job? = null
    private var finished = false
    // Kept only while the list is on screen, so a login chosen by hand can be read (the vault is closed meanwhile).
    // Cleared when the request ends, and on stop.
    private var unlockedWith: String? = null
    private var allLogins: List<EntrySummary> = emptyList()
    private val sheet = MutableTransitionState(false) // slides the sheet in, and out before the window closes
    private val biometric by lazy { BiometricVault(applicationContext) }
    private val autofill by lazy { AutofillVault(DatabaseStore(applicationContext)) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        usernameId = IntentCompat.getParcelableExtra(intent, EXTRA_USERNAME_ID, AutofillId::class.java)
        passwordId = IntentCompat.getParcelableExtra(intent, EXTRA_PASSWORD_ID, AutofillId::class.java)
        domain = intent.getStringExtra(EXTRA_DOMAIN)?.takeIf { it.isNotBlank() }
        app = intent.getStringExtra(EXTRA_APP)?.takeIf { it.isNotBlank() }
        val remembered = autofill.database()
        // exactly one of site and app
        if ((domain == null) == (app == null) || remembered == null || (usernameId == null && passwordId == null)) {
            setResult(Activity.RESULT_CANCELED)
            finish()
            return
        }
        label = domain ?: appLabel(app!!)
        database = remembered
        setContent {
            OxkeyTheme {
                AutofillSheet(
                    label = label,
                    isApp = app != null,
                    ui = ui,
                    visible = sheet,
                    fingerprint = canUseFingerprint(),
                    keyFileOnly = autofill.keyFileOnly(database),
                    onPassword = ::unlock,
                    onFingerprint = ::askFingerprint,
                    onPick = ::finishWith,
                    onBrowse = { ui = AuthUi.Browse(allLogins) },
                    onPickAny = ::pickAny,
                    onCancel = ::cancel,
                )
            }
        }
        sheet.targetState = true
        if (canUseFingerprint()) askFingerprint()
    }

    // the fingerprint keeps only the password, so not for key file databases (same rule as the app)
    private fun canUseFingerprint() =
        biometric.isAvailable() && biometric.hasSecret(database.toString()) && !autofill.hasKeyFile(database)

    private fun askFingerprint() {
        biometric.readSecret(database.toString(), this) { result ->
            result.onSuccess { unlock(it) }.onFailure {
                if (it is BiometricVault.Invalidated) {
                    biometric.forget(database.toString())
                    ui = AuthUi.Password(it.message)
                }
                // cancelled: stay on the password field
            }
        }
    }

    // A database that opens with its key file alone has no password to ask: the device's own lock is the check.
    private fun unlock(password: String) {
        if (finished || unlocking?.isActive == true) return
        if (!autofill.keyFileOnly(database)) return open(password)
        ui = AuthUi.Password(busy = true)
        biometric.confirmDevice(this, "Unlock Oxkey to fill") { result ->
            result.onSuccess { open(password) }.onFailure { ui = AuthUi.Password(if (it is BiometricVault.NoScreenLock) it.message else null) }
        }
    }

    private fun open(password: String) {
        if (finished || unlocking?.isActive == true) return
        ui = AuthUi.Password(busy = true)
        unlocking = lifecycleScope.launch {
            // open, match and close in one go: the vault is not kept while the user picks
            val (entries, others) = try {
                withContext(Dispatchers.Default) {
                    autofill.open(database, password).use { vault ->
                        (domain?.let { autofill.matches(vault, it) } ?: autofill.matchesApp(vault, app!!)) to autofill.all(vault)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                ui = AuthUi.Password(unlockMessage(e, autofill.hasKeyFile(database)))
                return@launch
            }
            allLogins = others
            unlockedWith = password.takeIf { others.isNotEmpty() }
            val canBrowse = others.isNotEmpty()
            when {
                entries.isEmpty() -> ui = AuthUi.Message("No login for $label in this database.", canBrowse)
                // a login for exactly this site (or app) is filled right away; one that only matches a parent
                // domain is shown first, so the user sees what is about to be filled
                entries.size == 1 && (app != null || sameHost(entries.single().url, domain!!)) -> finishWith(entries.single())
                else -> ui = AuthUi.Pick(entries, canBrowse)
            }
        }
    }

    // A login chosen by hand, maybe for another site: read it with a fresh open of the vault.
    private fun pickAny(entry: EntrySummary) {
        val password = unlockedWith ?: return
        val browse = ui as? AuthUi.Browse ?: return
        if (browse.busy || finished) return
        ui = browse.copy(busy = true)
        lifecycleScope.launch {
            val detail = try {
                withContext(Dispatchers.Default) { autofill.open(database, password).use { autofill.detail(it, entry.id) } }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                null
            }
            if (detail == null) ui = AuthUi.Message("Could not read this login.") else finishWith(detail)
        }
    }

    private fun finishWith(entry: EntryDetail) {
        if (finished) return
        finished = true
        forget()
        val result = Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, filled(this, entry, usernameId, passwordId))
        setResult(Activity.RESULT_OK, result)
        ui = AuthUi.Done(entry.title.ifBlank { label })
        // let the confirmation be seen; the system fills the form when the sheet is gone
        lifecycleScope.launch {
            delay(CONFIRM_MS)
            close()
        }
    }

    private fun forget() {
        unlockedWith = null
        allLogins = emptyList()
    }

    private fun cancel() {
        finished = true
        forget()
        setResult(Activity.RESULT_CANCELED)
        lifecycleScope.launch { close() }
    }

    private suspend fun close() {
        sheet.targetState = false
        delay(EXIT_MS)
        finish()
    }

    // The list of logins holds passwords: leaving the screen ends the request.
    override fun onStop() {
        if ((ui is AuthUi.Pick || ui is AuthUi.Browse) && !finished) cancel()
        super.onStop()
    }

    companion object {
        const val EXTRA_USERNAME_ID = "dev.oxkey.autofill.USERNAME_ID"
        const val EXTRA_PASSWORD_ID = "dev.oxkey.autofill.PASSWORD_ID"
        const val EXTRA_DOMAIN = "dev.oxkey.autofill.DOMAIN"
        const val EXTRA_APP = "dev.oxkey.autofill.APP"
        private const val CONFIRM_MS = 650L
        private const val EXIT_MS = 220L
    }

    // the app's name for the title; the package name when the system does not tell (or the app is hidden from us)
    private fun appLabel(packageName: String): String = try {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(packageName, 0)).toString()
    } catch (e: Exception) {
        packageName
    }
}
