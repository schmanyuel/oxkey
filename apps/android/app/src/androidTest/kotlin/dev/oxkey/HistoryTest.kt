package dev.oxkey

import android.content.Context
import android.net.Uri
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.ClipboardCleaner
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.FileSaver
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.EntryDetailScreen
import dev.oxkey.ui.EntryHistoryScreen
import dev.oxkey.ui.theme.OxkeyTheme
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import uniffi.oxkey_core.EntryDraft
import uniffi.oxkey_core.Vault

class HistoryTest {
    @get:Rule val rule = createComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext
    private lateinit var file: File
    private lateinit var session: VaultSession
    private lateinit var cleaner: ClipboardCleaner
    private lateinit var id: String
    private lateinit var groupId: String

    @Before
    fun setUp() {
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        file = File(context.cacheDir, "history.kdbx")
        instrumentation.context.assets.open("kdbx4-password.kdbx").use { i -> file.outputStream().use { i.copyTo(it) } }
        rule.runOnUiThread {
            session = VaultSession(DatabaseStore(context), FileSaver(context))
            session.chooseDatabase(Uri.fromFile(file))
            session.unlock("weakbox-test")
            cleaner = ClipboardCleaner(context, 60_000)
        }
        rule.waitUntil(20_000) { session.state.value is SessionState.Unlocked }
        id = session.search("Bank").single().id
        groupId = session.entry(id)!!.groupId
    }

    private fun rename(title: String) {
        val e = session.entry(id)!!
        session.saveEntry(groupId, EntryDraft(id = id, title = title, username = e.username, password = e.password, url = e.url, notes = e.notes, customFields = null, tags = null))
    }

    @Test
    fun anEntryWithoutHistoryOffersNone() {
        val fresh = session.saveEntry(groupId, EntryDraft(id = null, title = "Fresh", username = "", password = "", url = "", notes = "", customFields = null, tags = null))
        rule.setContent { OxkeyTheme { EntryDetailScreen(session, fresh, cleaner, onBack = {}) } }
        rule.onAllNodesWithText("History", substring = true).assertCountEquals(0)
    }

    @Test
    fun editingCreatesAVersionThatDetailLinksTo() {
        val before = session.history(id).size
        rename("Bank v2")
        var opened = false
        rule.setContent { OxkeyTheme { EntryDetailScreen(session, id, cleaner, onBack = {}, onHistory = { opened = true }) } }
        rule.onNodeWithText("History (${before + 1})").performClick()
        assertEquals(true, opened)
    }

    @Test
    fun theHistoryScreenListsOlderVersionsAndRestoresOne() {
        val before = session.history(id).size
        rename("Bank v2")
        var done = false
        rule.setContent { OxkeyTheme { EntryHistoryScreen(session, id, cleaner, onBack = {}, onRestored = { done = true }) } }
        // newest first: the snapshot of "Bank Login" is the first Restore button
        rule.onAllNodesWithText("Restore")[0].performClick()
        rule.onNodeWithText("Restore this version?").assertExists()
        rule.onNodeWithText("Restore version").performClick()
        rule.waitUntil(20_000) {
            val v = Vault.openBytes(file.readBytes(), "weakbox-test", null)
            v.search("Bank Login").isNotEmpty()
        }
        assertEquals(true, done)
        assertEquals("Bank Login", session.entry(id)!!.title)
        assertEquals(before + 2, session.history(id).size) // restoring snapshots the current version first
    }
}
