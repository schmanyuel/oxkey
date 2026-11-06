package dev.oxkey

import android.content.ClipboardManager
import android.content.Context
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.ClipboardCleaner
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.EntryDetailScreen
import dev.oxkey.ui.theme.OxkeyTheme
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import uniffi.oxkey_core.CustomField
import uniffi.oxkey_core.EntryDraft
import uniffi.oxkey_core.Vault

private val sixDigitCode = SemanticsMatcher("six digit code") { node ->
    node.config.getOrNull(SemanticsProperties.Text)?.any { Regex("\\d{3} \\d{3}").matches(it.text) } == true
}

class EntryDetailTest {
    @get:Rule val rule = createComposeRule()

    private val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
    private lateinit var session: VaultSession
    private lateinit var cleaner: ClipboardCleaner
    private lateinit var workMailId: String
    private lateinit var password: String

    @Before
    fun setUp() {
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        rule.runOnUiThread {
            session = VaultSession(DatabaseStore(context))
            session.chooseDatabase(TestFixtures.copy("kdbx4-password.kdbx"))
            session.unlock("weakbox-test")
            cleaner = ClipboardCleaner(context, 60_000)
        }
        rule.waitUntil(20_000) { session.state.value is SessionState.Unlocked }
        workMailId = session.search("Work Mail").single().id
        password = session.entry(workMailId)!!.password
    }

    private fun show(entryId: String) = rule.setContent {
        OxkeyTheme { EntryDetailScreen(session, entryId, cleaner, onBack = {}) }
    }

    @Test
    fun passwordHiddenUntilRevealed() {
        show(workMailId)
        rule.onNodeWithText(password).assertDoesNotExist()
        rule.onNodeWithContentDescription("Reveal password").performClick()
        rule.onNodeWithText(password).assertExists()
    }

    @Test
    fun copyPutsPasswordOnClipboard() {
        show(workMailId)
        rule.onNodeWithContentDescription("Copy password").performClick()
        var copied: String? = null
        rule.runOnUiThread {
            copied = context.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.text?.toString()
        }
        assertEquals(password, copied)
    }

    @Test
    fun totpEntryShowsSixDigitCode() {
        val file = File(context.cacheDir, "totp.kdbx").also { it.delete() }
        val vault = Vault.create(file.path, "pw", null)
        vault.saveEntry(
            vault.root().id,
            EntryDraft(
                id = null, title = "Shop", username = "me", password = "x", url = "", notes = "",
                customFields = listOf(CustomField("otp", "otpauth://totp/Shop?secret=JBSWY3DPEHPK3PXP", true)),
                tags = null,
            ),
        )
        vault.save()
        rule.runOnUiThread {
            session.lock()
            session.chooseDatabase(android.net.Uri.fromFile(file))
            session.unlock("pw")
        }
        rule.waitUntil(20_000) { session.state.value is SessionState.Unlocked }
        show(session.search("Shop").single().id)
        rule.waitUntil(5_000) {
            rule.onAllNodes(sixDigitCode).fetchSemanticsNodes().isNotEmpty()
        }
    }
}
