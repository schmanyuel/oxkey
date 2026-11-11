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
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.ExperimentalSharedTransitionApi
import androidx.compose.animation.togetherWith
import androidx.compose.animation.SharedTransitionLayout
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.withResumed
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import dev.oxkey.session.AutoLock
import dev.oxkey.session.BiometricVault
import dev.oxkey.session.ClipboardCleaner
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.BrowseNav
import dev.oxkey.ui.BrowseScreen
import dev.oxkey.ui.LocalShared
import dev.oxkey.ui.Motion
import dev.oxkey.ui.SharedScopes
import dev.oxkey.ui.EncryptionScreen
import dev.oxkey.ui.EntryDetailScreen
import dev.oxkey.ui.EntryEditorScreen
import dev.oxkey.ui.EntryHistoryScreen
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
    data class History(val id: String) : Screen { override val depth = 2 }
    data class Editor(val groupId: String, val entryId: String?) : Screen { override val depth = 2 }
    data object Encryption : Screen { override val depth = 1 }
}

@OptIn(ExperimentalSharedTransitionApi::class)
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
        // No screenshots, and no vault in the recent apps: the system shows the app icon instead of a thumbnail.
        // Release APKs are debug builds, so this cannot depend on the build type. The only way around it is
        // `am start --es debug_db <path> --es debug_pw <password>` on a debuggable build, which opens a database
        // without the file picker so screens can be checked with `adb exec-out screencap`.
        val debuggable = applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
        val path = intent.getStringExtra("debug_db")
        val password = intent.getStringExtra("debug_pw")
        if (debuggable && path != null && password != null) {
            if (savedInstanceState == null) {
                session.chooseDatabase(android.net.Uri.fromFile(java.io.File(path)))
                session.unlock(password)
            }
        } else {
            window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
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
                // with a key file the fingerprint keeps the password only; the key file is read from its remembered place
                val canUseFingerprint = biometricVault.isAvailable() && key != null
                // `secretsChanged` makes this read again after a secret was stored or dropped
                val fingerprintReady = secretsChanged >= 0 && canUseFingerprint && biometricVault.hasSecret(key.orEmpty())
                val askFingerprint = {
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
                HorizonBackground(inVault = state is SessionState.Unlocked) {
                    // Unlocking fades the lock screen out and lets the vault rise in. Locking is instant on
                    // purpose: nothing from the vault may linger on screen.
                    AnimatedContent(
                        targetState = state is SessionState.Unlocked,
                        transitionSpec = {
                            if (targetState) Motion.unlock() else EnterTransition.None togetherWith ExitTransition.None
                        },
                        label = "lock",
                    ) { vaultOpen ->
                    when {
                        vaultOpen -> {
                            val unlocked = state as? SessionState.Unlocked ?: return@AnimatedContent
                            // state kept here goes with the vault: locking leaves this branch
                            var screen by remember { mutableStateOf<Screen>(Screen.Browse) }
                            val nav = remember { BrowseNav() }
                            SharedTransitionLayout {
                            val sharedScope = this
                            AnimatedContent(
                                targetState = screen,
                                transitionSpec = {
                                    val forward = targetState.depth > initialState.depth
                                    val toEditor = targetState is Screen.Editor
                                    val fromEditor = initialState is Screen.Editor
                                    when {
                                        toEditor -> Motion.sheetIn()
                                        fromEditor -> Motion.sheetOut()
                                        forward -> Motion.open()
                                        else -> Motion.close()
                                    }.apply { targetContentZIndex = if (fromEditor) 0f else targetState.depth.toFloat() }
                                },
                                label = "screen",
                            ) { shown ->
                              CompositionLocalProvider(LocalShared provides SharedScopes(sharedScope, this)) {
                              when (shown) {
                                Screen.Browse -> BrowseScreen(
                                    session,
                                    unlocked,
                                    onOpenEntry = { screen = Screen.Detail(it) },
                                    onNewEntry = { screen = Screen.Editor(it, null) },
                                    onAllowEditing = { pickDatabase.launch(arrayOf("*/*")) },
                                    onEncryption = { screen = Screen.Encryption },
                                    nav = nav,
                                )
                                Screen.Encryption -> EncryptionScreen(session) { screen = Screen.Browse }
                                is Screen.Detail -> EntryDetailScreen(
                                    session,
                                    shown.id,
                                    clipboard,
                                    onBack = { screen = Screen.Browse },
                                    onEdit = { screen = Screen.Editor(session.entry(shown.id)?.groupId.orEmpty(), shown.id) },
                                    onHistory = { screen = Screen.History(shown.id) },
                                )
                                is Screen.History -> EntryHistoryScreen(
                                    session,
                                    shown.id,
                                    clipboard,
                                    onBack = { screen = Screen.Detail(shown.id) },
                                    onRestored = { screen = Screen.Detail(shown.id) },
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
                            }
                        }
                        else -> {
                        // The fingerprint prompt comes up by itself when the lock screen does: on launch, and when
                        // the vault locked itself while the app was away. Cancelling leaves the button; the prompt
                        // is asked once per screen (and again only if the database or the stored secret changes).
                        val lifecycle = LocalLifecycleOwner.current.lifecycle
                        LaunchedEffect(fingerprintReady, key) {
                            if (fingerprintReady) lifecycle.withResumed { askFingerprint() }
                        }
                        UnlockScreen(
                            session,
                            onChooseDatabase = { pickDatabase.launch(arrayOf("*/*")) },
                            onChooseKeyFile = { pickKeyFile.launch(arrayOf("*/*")) },
                            biometric = if (fingerprintReady) askFingerprint else null,
                            fingerprintOffer = if (canUseFingerprint && !fingerprintReady) {
                                FingerprintOffer(offerFingerprint) { offerFingerprint = it }
                            } else {
                                null
                            },
                            onUnlocked = { password ->
                                // a database that opens with the key file alone has no password to keep
                                if (offerFingerprint && canUseFingerprint && password.isNotEmpty()) {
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
    }
}
