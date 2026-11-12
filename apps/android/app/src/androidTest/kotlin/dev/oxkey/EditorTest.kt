package dev.oxkey

import android.content.Context
import android.net.Uri
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.onChildAt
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
import uniffi.oxkey_core.CustomField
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

    private fun savedFields(title: String): List<CustomField> {
        val v = Vault.openBytes(file.readBytes(), "weakbox-test", null)
        return v.search(title).firstOrNull()?.let { v.entry(it.id).customFields }.orEmpty()
    }

    @Test
    fun aCustomFieldCanBeAddedAndIsSaved() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        val n = session.entry(id)!!.customFields.size
        rule.setContent { OxkeyTheme { EntryEditorScreen(session, groupId, id, onDone = {}) } }
        rule.onNodeWithText("Add field").performClick()
        rule.onNodeWithTag("field-name-$n").performTextInput("Account no")
        rule.onNodeWithTag("field-value-$n").performTextInput("12345")
        rule.onNodeWithText("Save").performClick()
        rule.waitUntil(20_000) { savedFields("Bank").any { it.key == "Account no" && it.value == "12345" } }
    }

    @Test
    fun aProtectedCustomFieldIsSavedAsProtected() {
        val root = (session.state.value as SessionState.Unlocked).root.id
        rule.setContent { OxkeyTheme { EntryEditorScreen(session, root, null, onDone = {}) } }
        rule.onNodeWithTag("title").performTextInput("With Secret")
        rule.onNodeWithText("Add field").performClick()
        rule.onNodeWithTag("field-name-0").performTextInput("PIN")
        rule.onNodeWithTag("field-value-0").performTextInput("9876")
        rule.onNodeWithContentDescription("Protect field").performClick()
        rule.onNodeWithText("Save").performClick()
        rule.waitUntil(20_000) { savedFields("With Secret").any { it.key == "PIN" && it.protected } }
    }

    @Test
    fun existingCustomFieldsAreKeptAndCanBeRemoved() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        session.saveEntry(
            groupId,
            uniffi.oxkey_core.EntryDraft(
                id = id, title = "Bank Login", username = "", password = "", url = "", notes = "",
                customFields = listOf(CustomField("Keep", "1", false), CustomField("Drop", "2", false)), tags = null,
            ),
        )
        // the core decides the order of the fields, so look up where "Drop" ended up
        val drop = session.entry(id)!!.customFields.indexOfFirst { it.key == "Drop" }
        rule.setContent { OxkeyTheme { EntryEditorScreen(session, groupId, id, onDone = {}) } }
        rule.onNodeWithTag("field-name-0").assertExists()
        rule.onNodeWithTag("field-name-1").assertExists()
        rule.onAllNodesWithContentDescription("Remove field")[drop].performClick()
        rule.onNodeWithText("Save").performClick()
        rule.waitUntil(20_000) { savedFields("Bank").map { it.key } == listOf("Keep") }
    }

    @Test
    fun aFieldWithoutNameShowsTheCoreError() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        val n = session.entry(id)!!.customFields.size
        rule.setContent { OxkeyTheme { EntryEditorScreen(session, groupId, id, onDone = {}) } }
        rule.onNodeWithText("Add field").performClick()
        rule.onNodeWithTag("field-value-$n").performTextInput("orphan")
        rule.onNodeWithText("Save").performClick()
        rule.onNodeWithTag("error").assertExists()
    }

    private fun savedUrls(title: String): List<String> {
        val v = Vault.openBytes(file.readBytes(), "weakbox-test", null)
        return v.search(title).firstOrNull()?.let { v.entry(it.id).extraUrls }.orEmpty()
    }

    @Test
    fun aSecondWebsiteCanBeAddedToAnExistingEntry() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        rule.setContent { OxkeyTheme { EntryEditorScreen(session, groupId, id, onDone = {}) } }
        rule.onNodeWithText("Add website").performClick()
        rule.onNodeWithTag("extra-url-0").performTextInput("https://bank.example.net")
        rule.onNodeWithText("Save").performClick()
        rule.waitUntil(20_000) { savedUrls("Bank") == listOf("https://bank.example.net") }
        assertTrue(session.entry(id)!!.extraUrls == listOf("https://bank.example.net"))
    }

    @Test
    fun anAppIsPickedFromTheInstalledAppsAndSavedAsAnAddress() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        rule.setContent { OxkeyTheme { EntryEditorScreen(session, groupId, id, onDone = {}) } }
        rule.onNodeWithText("Add app").performClick()
        rule.onNodeWithTag("app-list").onChildAt(0).performClick()
        rule.onNodeWithText("Save").performClick()
        rule.waitUntil(20_000) { savedUrls("Bank").singleOrNull()?.startsWith("androidapp://") == true }
    }

    @Test
    fun existingAddressesAreShownAsAddressesAndCanBeRemoved() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        val d = session.entry(id)!!
        session.saveEntry(
            groupId,
            uniffi.oxkey_core.EntryDraft(
                id = id, title = d.title, username = d.username, password = d.password, url = d.url, notes = d.notes,
                customFields = listOf(CustomField("Keep", "1", false)), tags = null,
                extraUrls = listOf("https://one.example", "androidapp://com.android.settings"),
            ),
        )
        rule.setContent { OxkeyTheme { EntryEditorScreen(session, groupId, id, onDone = {}) } }
        rule.onNodeWithTag("extra-url-0").assertExists()
        rule.onNodeWithTag("field-name-0").assertExists() // "Keep"
        rule.onNodeWithTag("field-name-1").assertDoesNotExist() // the address fields are not custom fields here
        rule.onAllNodesWithContentDescription("Remove address")[0].performClick()
        rule.onNodeWithText("Save").performClick()
        rule.waitUntil(20_000) { savedUrls("Bank") == listOf("androidapp://com.android.settings") }
        assertTrue(savedFields("Bank").map { it.key }.contains("Keep"))
    }

    @Test
    fun theDetailShowsAnAppByNameNotAsAnAddress() {
        val id = session.search("Bank").single().id
        val d = session.entry(id)!!
        session.saveEntry(
            d.groupId,
            uniffi.oxkey_core.EntryDraft(
                id = id, title = d.title, username = d.username, password = d.password, url = d.url, notes = d.notes,
                customFields = null, tags = null, extraUrls = listOf("androidapp://com.android.settings", "https://two.example"),
            ),
        )
        rule.setContent { OxkeyTheme { EntryDetailScreen(session, id, cleaner, onBack = {}) } }
        rule.onNodeWithText("App").assertExists()
        rule.onNodeWithText("https://two.example").assertExists()
        rule.onAllNodesWithText("androidapp://com.android.settings").assertCountEquals(0)
        rule.onAllNodesWithText("KP2A_URL_1").assertCountEquals(0)
    }
}
