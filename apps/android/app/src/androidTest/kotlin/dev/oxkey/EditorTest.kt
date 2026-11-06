package dev.oxkey

import android.content.Context
import android.net.Uri
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.ClipboardCleaner
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.FileSaver
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.EntryDetailScreen
import dev.oxkey.ui.EntryEditorScreen
import dev.oxkey.ui.theme.OxkeyTheme
import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import uniffi.oxkey_core.Vault

class EditorTest {
    @get:Rule val rule = createComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext
    private lateinit var file: File
    private lateinit var session: VaultSession
    private lateinit var cleaner: ClipboardCleaner

    @Before
    fun setUp() {
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        file = File(context.cacheDir, "editor.kdbx")
        instrumentation.context.assets.open("kdbx4-password.kdbx").use { i -> file.outputStream().use { i.copyTo(it) } }
        open(FileSaver(context))
    }

    private fun open(saver: FileSaver) {
        rule.runOnUiThread {
            session = VaultSession(DatabaseStore(context), saver)
            session.chooseDatabase(Uri.fromFile(file))
            session.unlock("weakbox-test")
            cleaner = ClipboardCleaner(context, 60_000)
        }
        rule.waitUntil(20_000) { session.state.value is SessionState.Unlocked }
    }

    private fun fileHas(title: String) = Vault.openBytes(file.readBytes(), "weakbox-test", null).search(title).isNotEmpty()

    @Test
    fun editingAnEntrySavesItsNewTitle() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        rule.setContent { OxkeyTheme { EntryEditorScreen(session, groupId, id, onDone = {}) } }
        rule.onNodeWithTag("title").performTextClearance()
        rule.onNodeWithTag("title").performTextInput("Bank Edited")
        rule.onNodeWithText("Save").performClick()
        rule.waitUntil(20_000) { fileHas("Bank Edited") }
    }

    @Test
    fun aNewEntryIsCreatedInTheGivenGroup() {
        val root = (session.state.value as SessionState.Unlocked).root.id
        rule.setContent { OxkeyTheme { EntryEditorScreen(session, root, null, onDone = {}) } }
        rule.onNodeWithTag("title").performTextInput("Created Here")
        rule.onNodeWithTag("username").performTextInput("me")
        rule.onNodeWithText("Save").performClick()
        rule.waitUntil(20_000) { fileHas("Created Here") }
    }

    @Test
    fun detailOffersEditAndDeleteWhenTheFileIsWritable() {
        val id = session.search("Bank").single().id
        rule.setContent { OxkeyTheme { EntryDetailScreen(session, id, cleaner, onBack = {}) } }
        rule.onNodeWithContentDescription("Edit").assertExists()
        rule.onNodeWithContentDescription("Delete").assertExists()
    }

    @Test
    fun deletingAsksFirstAndThenMovesTheEntryToTheRecycleBin() {
        val id = session.search("Bank").single().id
        var deleted = false
        rule.setContent { OxkeyTheme { EntryDetailScreen(session, id, cleaner, onBack = {}, onDeleted = { deleted = true }) } }
        rule.onNodeWithContentDescription("Delete").performClick()
        rule.onNodeWithText("Move to the recycle bin?").assertExists()
        rule.onNodeWithText("Move").performClick()
        rule.waitUntil(20_000) {
            Vault.openBytes(file.readBytes(), "weakbox-test", null).search("Bank Login").isEmpty()
        }
        assertTrue(deleted)
    }

    @Test
    fun cancellingTheDeleteKeepsTheEntry() {
        val id = session.search("Bank").single().id
        rule.setContent { OxkeyTheme { EntryDetailScreen(session, id, cleaner, onBack = {}) } }
        rule.onNodeWithContentDescription("Delete").performClick()
        rule.onNodeWithText("Cancel").performClick()
        rule.onAllNodesWithText("Move to the recycle bin?").assertCountEquals(0)
        assertTrue(fileHas("Bank Login"))
    }

    @Test
    fun aReadOnlyFileHidesEditing() {
        val readOnly = object : FileSaver(context) {
            override fun canWrite(uri: Uri) = false
        }
        open(readOnly)
        val id = session.search("Bank").single().id
        rule.setContent { OxkeyTheme { EntryDetailScreen(session, id, cleaner, onBack = {}) } }
        rule.onAllNodesWithContentDescription("Edit").assertCountEquals(0)
        rule.onAllNodesWithContentDescription("Delete").assertCountEquals(0)
    }
}
