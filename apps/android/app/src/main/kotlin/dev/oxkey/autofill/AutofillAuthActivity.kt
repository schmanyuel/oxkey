package dev.oxkey.autofill

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.WindowManager
import android.view.autofill.AutofillId
import android.view.autofill.AutofillManager
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.lifecycleScope
import dev.oxkey.session.BiometricVault
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.message
import dev.oxkey.ui.theme.OxkeyTheme
import dev.oxkey.ui.theme.Palette
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.oxkey_core.EntryDetail
import uniffi.oxkey_core.VaultException

/** What the unlock screen shows. */
internal sealed interface AuthUi {
    data class Password(val error: String? = null, val busy: Boolean = false) : AuthUi
    data class Pick(val entries: List<EntryDetail>) : AuthUi
    data class Message(val text: String) : AuthUi
}

/**
 * Unlocks Oxkey for one fill: fingerprint or master password, then the logins for the page's domain
 * (a list to pick from when there are several). The values go back to the system as a dataset; the
 * private copy of the vault is closed when this activity ends. Not exported: only the service's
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
    private val biometric by lazy { BiometricVault(applicationContext) }
    private val autofill by lazy { AutofillVault(DatabaseStore(applicationContext)) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        usernameId = IntentCompat.getParcelableExtra(intent, EXTRA_USERNAME_ID, AutofillId::class.java)
        passwordId = IntentCompat.getParcelableExtra(intent, EXTRA_PASSWORD_ID, AutofillId::class.java)
        domain = intent.getStringExtra(EXTRA_DOMAIN)?.takeIf { it.isNotBlank() }
        app = intent.getStringExtra(EXTRA_APP)?.takeIf { it.isNotBlank() }
        val remembered = autofill.database()
        // exactly one of site and app
        if ((domain == null) == (app == null) || remembered == null || (usernameId == null && passwordId == null)) {
            cancel()
            return
        }
        label = domain ?: appLabel(app!!)
        database = remembered
        setContent {
            OxkeyTheme {
                AutofillScreen(
                    domain = label,
                    ui = ui,
                    fingerprint = canUseFingerprint(),
                    onPassword = ::unlock,
                    onFingerprint = ::askFingerprint,
                    onPick = ::finishWith,
                    onCancel = ::cancel,
                )
            }
        }
        if (canUseFingerprint()) askFingerprint()
    }

    private fun canUseFingerprint() = biometric.isAvailable() && biometric.hasSecret(database.toString())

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

    private fun unlock(password: String) {
        if (finished || unlocking?.isActive == true) return
        ui = AuthUi.Password(busy = true)
        unlocking = lifecycleScope.launch {
            // open, match and close in one go: the vault is not kept while the user picks
            val entries = try {
                withContext(Dispatchers.Default) {
                    autofill.open(database, password).use { vault ->
                        domain?.let { autofill.matches(vault, it) } ?: autofill.matchesApp(vault, app!!)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                ui = AuthUi.Password(
                    if (e is VaultException.WrongCredentials) {
                        "Wrong password. Databases that need a key file can't be used for autofill yet."
                    } else {
                        message(e)
                    },
                )
                return@launch
            }
            when {
                entries.isEmpty() -> ui = AuthUi.Message("No login for $label in this database.")
                // a login for exactly this site (or app) is filled right away; one that only matches a parent
                // domain is shown first, so the user sees what is about to be filled
                entries.size == 1 && (app != null || sameHost(entries.single().url, domain!!)) -> finishWith(entries.single())
                else -> ui = AuthUi.Pick(entries)
            }
        }
    }

    private fun finishWith(entry: EntryDetail) {
        if (finished) return
        finished = true
        val result = Intent().putExtra(AutofillManager.EXTRA_AUTHENTICATION_RESULT, filled(this, entry, usernameId, passwordId))
        setResult(Activity.RESULT_OK, result)
        finish()
    }

    private fun cancel() {
        finished = true
        setResult(Activity.RESULT_CANCELED)
        finish()
    }

    // The list of logins holds passwords: leaving the screen ends the request.
    override fun onStop() {
        if (ui is AuthUi.Pick && !finished) cancel()
        super.onStop()
    }

    companion object {
        const val EXTRA_USERNAME_ID = "dev.oxkey.autofill.USERNAME_ID"
        const val EXTRA_PASSWORD_ID = "dev.oxkey.autofill.PASSWORD_ID"
        const val EXTRA_DOMAIN = "dev.oxkey.autofill.DOMAIN"
        const val EXTRA_APP = "dev.oxkey.autofill.APP"
    }

    // the app's name for the title; the package name when the system does not tell (or the app is hidden from us)
    private fun appLabel(packageName: String): String = try {
        packageManager.getApplicationLabel(packageManager.getApplicationInfo(packageName, 0)).toString()
    } catch (e: Exception) {
        packageName
    }
}

@Composable
private fun AutofillScreen(
    domain: String,
    ui: AuthUi,
    fingerprint: Boolean,
    onPassword: (String) -> Unit,
    onFingerprint: () -> Unit,
    onPick: (EntryDetail) -> Unit,
    onCancel: () -> Unit,
) {
    Column(
        Modifier.fillMaxSize().background(Palette.horizonBase).systemBarsPadding().imePadding()
            .verticalScroll(rememberScrollState()).padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text("Autofill with Oxkey", style = MaterialTheme.typography.headlineMedium, color = Palette.onSurface)
        Text(domain, style = MaterialTheme.typography.bodyLarge, color = Palette.onSurfaceMuted, modifier = Modifier.testTag("domain"))
        when (ui) {
            is AuthUi.Password -> PasswordPrompt(ui, fingerprint, onPassword, onFingerprint)
            is AuthUi.Pick -> {
                Text("Choose a login", style = MaterialTheme.typography.labelMedium, color = Palette.onSurfaceMuted)
                Column(Modifier.fillMaxWidth().background(Palette.card, RoundedCornerShape(16.dp))) {
                    ui.entries.forEach { e ->
                        Column(Modifier.fillMaxWidth().clickable { onPick(e) }.padding(16.dp)) {
                            Text(e.title.ifBlank { "Untitled" }, style = MaterialTheme.typography.bodyLarge, color = Palette.onSurface)
                            if (e.username.isNotEmpty()) Text(e.username, style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted)
                            hostOf(e.url)?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted) }
                        }
                    }
                }
            }
            is AuthUi.Message -> Text(ui.text, color = Palette.onSurface, modifier = Modifier.testTag("message"))
        }
        TextButton(onClick = onCancel) { Text("Cancel", color = Palette.accent) }
    }
}

@Composable
private fun PasswordPrompt(state: AuthUi.Password, fingerprint: Boolean, onPassword: (String) -> Unit, onFingerprint: () -> Unit) {
    var password by remember { mutableStateOf("") }
    OutlinedTextField(
        value = password,
        onValueChange = { password = it },
        modifier = Modifier.fillMaxWidth().testTag("password"),
        label = { Text("Master password") },
        singleLine = true,
        enabled = !state.busy,
        shape = RoundedCornerShape(14.dp),
        visualTransformation = PasswordVisualTransformation(),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
    )
    state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("error")) }
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Button(onClick = { onPassword(password) }, enabled = !state.busy && password.isNotEmpty()) {
            Text(if (state.busy) "Unlocking…" else "Unlock")
        }
        if (fingerprint) TextButton(onClick = onFingerprint, enabled = !state.busy) { Text("Use fingerprint", color = Palette.accent) }
    }
    Spacer(Modifier.height(4.dp))
}
