package dev.oxkey

import android.content.Context
import android.net.Uri
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.FileSaver
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.EncryptionScreen
import dev.oxkey.ui.theme.OxkeyTheme
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import uniffi.oxkey_core.Cipher
import uniffi.oxkey_core.Vault

class EncryptionTest {
    @get:Rule val rule = createComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext
    private lateinit var file: File
    private lateinit var session: VaultSession

    @Before
    fun setUp() {
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        file = File(context.cacheDir, "encryption.kdbx")
        instrumentation.context.assets.open("kdbx4-password.kdbx").use { i -> file.outputStream().use { i.copyTo(it) } }
        rule.runOnUiThread {
            session = VaultSession(DatabaseStore(context), FileSaver(context))
            session.chooseDatabase(Uri.fromFile(file))
            session.unlock("weakbox-test")
        }
        rule.waitUntil(20_000) { session.state.value is SessionState.Unlocked }
    }

    @Test
    fun saveOnlyIsSwitchedOnTheScreenAndEndsUpInTheFile() {
        rule.setContent { OxkeyTheme { EncryptionScreen(session) {} } }
        assertEquals(false, session.saveOnly())
        rule.onNodeWithTag("save-only").performClick()
        assertEquals(true, session.saveOnly())
        // the flag is part of the file: autosave writes it
        rule.waitUntil(20_000) {
            runCatching { Vault.openBytes(file.readBytes(), "weakbox-test", null).use { it.saveOnly() } }.getOrDefault(false)
        }
        rule.onNodeWithTag("save-only").performClick()
        assertEquals(false, session.saveOnly())
    }

    @Test
    fun applyingNewSettingsRewritesTheFile() {
        var closed = false
        rule.setContent { OxkeyTheme { EncryptionScreen(session) { closed = true } } }
        rule.onNodeWithTag("unlock-0.3 s").performClick()
        rule.onNodeWithTag("memory-32 MiB").performClick()
        rule.onNodeWithTag("cipher-ChaCha20").performClick()
        // the phone times itself first; the result line shows the iterations once it is done
        rule.waitUntil(30_000) { rule.onAllNodesWithText("iterations", substring = true).fetchSemanticsNodes().size > 1 }
        rule.onNodeWithTag("encryption-apply").performClick()
        rule.waitUntil(60_000) { closed }

        val saved = Vault.openBytes(file.readBytes(), "weakbox-test", null).encryptionSettings()
        assertEquals(Cipher.CHA_CHA20, saved.cipher)
        assertEquals(32u, saved.memoryMib)
    }
}
