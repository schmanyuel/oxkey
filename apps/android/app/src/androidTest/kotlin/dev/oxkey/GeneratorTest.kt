package dev.oxkey

import android.content.Context
import android.net.Uri
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.EntryEditorScreen
import dev.oxkey.ui.theme.OxkeyTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import uniffi.oxkey_core.Vault

class GeneratorTest {
    @get:Rule val rule = createComposeRule()

    private lateinit var session: VaultSession
    private lateinit var file: java.io.File

    @Before
    fun setUp() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        val uri = TestFixtures.copy("kdbx4-password.kdbx")
        file = java.io.File(uri.path!!)
        rule.runOnUiThread {
            session = VaultSession(DatabaseStore(context))
            session.chooseDatabase(uri)
            session.unlock("weakbox-test")
        }
        rule.waitUntil(20_000) { session.state.value is SessionState.Unlocked }
        val root = (session.state.value as SessionState.Unlocked).root.id
        rule.setContent { OxkeyTheme { EntryEditorScreen(session, root, null, onDone = {}) } }
    }

    private fun savedPassword(title: String): String? = Vault.openBytes(file.readBytes(), "weakbox-test", null)
        .search(title).firstOrNull()?.let { Vault.openBytes(file.readBytes(), "weakbox-test", null).entry(it.id).password }

    @Test
    fun generatedPasswordFillsTheEditorAndIsSaved() {
        rule.onNodeWithContentDescription("Generate password").performClick()
        rule.onNodeWithText("Use").performClick()
        rule.onNodeWithTag("title").performTextInput("Gen Entry")
        rule.onNodeWithText("Save").performClick()
        rule.waitUntil(20_000) { savedPassword("Gen Entry") != null }
        val pw = savedPassword("Gen Entry")!!
        assertEquals(20, pw.length)
    }

    @Test
    fun theGeneratorOffersAFreshPasswordEachTime() {
        rule.onNodeWithContentDescription("Generate password").performClick()
        val first = rule.onNodeWithTag("generated").fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.Text].joinToString { it.text }
        rule.onNodeWithContentDescription("Generate again").performClick()
        val second = rule.onNodeWithTag("generated").fetchSemanticsNode().config[androidx.compose.ui.semantics.SemanticsProperties.Text].joinToString { it.text }
        assertNotEquals(first, second)
    }
}
