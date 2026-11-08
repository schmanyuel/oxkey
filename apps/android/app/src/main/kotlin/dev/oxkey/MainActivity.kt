package dev.oxkey

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.IntentFilter
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import dev.oxkey.session.AutoLock
import dev.oxkey.session.BiometricVault
import dev.oxkey.session.ClipboardCleaner
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.BrowseScreen
import dev.oxkey.ui.EntryDetailScreen
import dev.oxkey.ui.EntryEditorScreen
import dev.oxkey.ui.HorizonBackground
import dev.oxkey.ui.FingerprintOffer
import dev.oxkey.ui.UnlockScreen
import dev.oxkey.ui.theme.OxkeyTheme
import uniffi.oxkey_core.VaultException

/** The database picker also asks for write access, so changes can be saved back. */
private class OpenDocumentForEditing : ActivityResultContracts.OpenDocument() {
    override fun createIntent(context: Context, input: Array<String>): Intent =
        super.createIntent(context, input).addFlags(
            Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION,
        )
}

private sealed interface Screen {
    /** How deep the screen is in the stack; decides the direction of the slide. */
    val depth: Int

    data object Browse : Screen { override val depth = 0 }
    data class Detail(val id: String) : Screen { override val depth = 1 }
    data class Editor(val groupId: String, val entryId: String?) : Screen { override val depth = 2 }
}

class MainActivity : FragmentActivity() {
    private var screenOff: BroadcastReceiver? = null
    private val clipboard by lazy { ClipboardCleaner(applicationContext) }
    private val biometricVault by lazy { BiometricVault(applicationContext) }
    private val session: VaultSession by viewModels {
        viewModelFactory { initializer { VaultSession(DatabaseStore(applicationContext)) } }
    }

    override fun onDestroy() {
        screenOff?.let(::unregisterReceiver)
        super.onDestroy()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // No screenshots, and a blank thumbnail in the recent apps. Debug builds skip this so the
        // design can be checked with `adb exec-out screencap`; a release build is never debuggable.
        val debuggable = applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
        if (!debuggable) {
            window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        } else if (savedInstanceState == null) {
            // Debug builds only: `am start --es debug_db <path> --es debug_pw <password>` opens a database
            // without the file picker, so screens can be checked on an emulator.
            val path = intent.getStringExtra("debug_db")
            val password = intent.getStringExtra("debug_pw")
            if (path != null && password != null) {
                session.chooseDatabase(android.net.Uri.fromFile(java.io.File(path)))
                session.unlock(password)
            }
        }
        val autoLock = AutoLock(session)
        screenOff = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) = autoLock.onScreenOff()
        }
        registerReceiver(screenOff, IntentFilter(Intent.ACTION_SCREEN_OFF))
        setContent {
            OxkeyTheme {
                val state by session.state.collectAsState()
                // a copied password does not outlive the unlocked vault
                LaunchedEffect(state) { if (state is SessionState.Locked) clipboard.clearNow() }
                val pickDatabase = rememberLauncherForActivityResult(OpenDocumentForEditing()) {
                    it?.let(session::chooseDatabase)
                }
                val pickKeyFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
                    it?.let(session::chooseKeyFile)
                }
                var offerFingerprint by remember { mutableStateOf(false) }
                var secretsChanged by remember { mutableIntStateOf(0) }
                val key by session.databaseKey.collectAsState()
                val hasKeyFile by session.hasKeyFile.collectAsState()
                val canUseFingerprint = biometricVault.isAvailable() && key != null && !hasKeyFile
                // `secretsChanged` makes this read again after a secret was stored or dropped
                val fingerprintReady = secretsChanged >= 0 && canUseFingerprint && biometricVault.hasSecret(key.orEmpty())
                HorizonBackground(inVault = state is SessionState.Unlocked) {
                    when (state) {
                        is SessionState.Unlocked -> {
                            // state kept here goes with the vault: locking leaves this branch
                            var screen by remember { mutableStateOf<Screen>(Screen.Browse) }
                            AnimatedContent(
                                targetState = screen,
                                transitionSpec = {
                                    // deeper screens slide in from the right, going back slides them out again
                                    val forward = targetState.depth > initialState.depth
                                    val dir = if (forward) 1 else -1
                                    (slideInHorizontally(tween(320, easing = FastOutSlowInEasing)) { it / 5 * dir } + fadeIn(tween(240, delayMillis = 60)))
                                        .togetherWith(slideOutHorizontally(tween(320, easing = FastOutSlowInEasing)) { -it / 8 * dir } + fadeOut(tween(160)))
                                },
                                label = "screen",
                            ) { shown ->
                              when (shown) {
                                Screen.Browse -> BrowseScreen(
                                    session,
                                    state as SessionState.Unlocked,
                                    onOpenEntry = { screen = Screen.Detail(it) },
                                    onNewEntry = { screen = Screen.Editor(it, null) },
                                    onAllowEditing = { pickDatabase.launch(arrayOf("*/*")) },
                                )
                                is Screen.Detail -> EntryDetailScreen(
                                    session,
                                    shown.id,
                                    clipboard,
                                    onBack = { screen = Screen.Browse },
                                    onEdit = { screen = Screen.Editor(session.entry(shown.id)?.groupId.orEmpty(), shown.id) },
                                )
                                is Screen.Editor -> EntryEditorScreen(session, shown.groupId, shown.entryId) { saved ->
                                    screen = when {
                                        saved != null -> Screen.Detail(saved)
                                        shown.entryId != null -> Screen.Detail(shown.entryId)
                                        else -> Screen.Browse
                                    }
                                }
                              }
                            }
                        }
                        else -> UnlockScreen(
                            session,
                            onChooseDatabase = { pickDatabase.launch(arrayOf("*/*")) },
                            onChooseKeyFile = { pickKeyFile.launch(arrayOf("*/*")) },
                            biometric = if (fingerprintReady) {
                                {
                                    biometricVault.readSecret(key!!, this@MainActivity) { result ->
                                        result.onSuccess {
                                            // a stored password that no longer opens the database is dropped
                                            session.unlock(it, onFailed = { error ->
                                                if (error is VaultException.WrongCredentials) {
                                                    biometricVault.forget(key!!)
                                                    secretsChanged++
                                                }
                                            })
                                        }.onFailure {
                                            if (it is BiometricVault.Invalidated) {
                                                secretsChanged++
                                                session.showError(it.message.orEmpty())
                                            }
                                        }
                                    }
                                }
                            } else {
                                null
                            },
                            fingerprintOffer = if (canUseFingerprint && !fingerprintReady) {
                                FingerprintOffer(offerFingerprint) { offerFingerprint = it }
                            } else {
                                null
                            },
                            onUnlocked = { password ->
                                if (offerFingerprint && canUseFingerprint) {
                                    biometricVault.storeSecret(key!!, password, this@MainActivity) { secretsChanged++ }
                                }
                                offerFingerprint = false
                            },
                        )
                    }
                }
            }
        }
    }
}
