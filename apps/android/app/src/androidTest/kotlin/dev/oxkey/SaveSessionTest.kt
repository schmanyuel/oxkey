package dev.oxkey

import android.content.Context
import android.net.Uri
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import java.io.File
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import uniffi.oxkey_core.EntryDraft
import uniffi.oxkey_core.Vault

class SaveSessionTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext
    private lateinit var file: File
    private lateinit var session: VaultSession

    @Before
    fun setUp() {
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        file = File(context.cacheDir, "save-session.kdbx")
        instrumentation.context.assets.open("kdbx4-password.kdbx").use { i -> file.outputStream().use { i.copyTo(it) } }
        instrumentation.runOnMainSync {
            session = VaultSession(DatabaseStore(context))
            session.chooseDatabase(Uri.fromFile(file))
            session.unlock("weakbox-test")
        }
        awaitUnlocked()
    }

    private fun awaitUnlocked() = runBlocking {
        withTimeout(20_000) { session.state.first { it is SessionState.Unlocked } }
    }

    private fun onMain(block: () -> Unit) = instrumentation.runOnMainSync { block() }

    private fun draft(id: String?, title: String) = EntryDraft(
        id = id, title = title, username = "u", password = "p", url = "", notes = "", customFields = null, tags = null,
    )

    private fun fileHas(title: String): Boolean =
        Vault.openBytes(file.readBytes(), "weakbox-test", null).search(title).isNotEmpty()

    private fun waitUntil(ms: Long = 20_000, check: () -> Boolean) {
        val end = System.currentTimeMillis() + ms
        while (System.currentTimeMillis() < end && !check()) Thread.sleep(100)
    }

    @Test
    fun editedEntryIsWrittenToTheFile() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        onMain { session.saveEntry(groupId, draft(id, "Bank Renamed")) }
        waitUntil { !session.unsaved.value && fileHas("Bank Renamed") }
        assertTrue(fileHas("Bank Renamed"))
        assertEquals(false, session.unsaved.value)
    }

    @Test
    fun newEntryIsWrittenToTheFile() {
        val root = (session.state.value as SessionState.Unlocked).root.id
        onMain { session.saveEntry(root, draft(null, "Brand New")) }
        waitUntil { fileHas("Brand New") }
        assertTrue(fileHas("Brand New"))
    }

    @Test
    fun deletedEntryGoesToTheRecycleBin() {
        val id = session.search("Bank").single().id
        onMain { session.deleteEntry(id) }
        waitUntil { (session.state.value as? SessionState.Unlocked)?.recycleBinId != null && !session.unsaved.value }
        assertNotNull((session.state.value as SessionState.Unlocked).recycleBinId)
        // the file on disk has the bin too, and the entry is no longer found outside it
        val reopened = Vault.openBytes(file.readBytes(), "weakbox-test", null)
        assertNotNull(reopened.recycleBinId())
        assertTrue(reopened.search("Bank Login").isEmpty())
    }

    @Test
    fun lockingFlushesAPendingSave() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        onMain { session.saveEntry(groupId, draft(id, "Saved On Lock")); session.lock() }
        waitUntil { fileHas("Saved On Lock") }
        assertTrue(fileHas("Saved On Lock"))
    }

    @Test
    fun aFileThatCannotBeMergedIsNotOverwritten() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        // another database under another password: nothing to merge
        val elsewhere = Vault.createBytes("Other", "another-password", null).exportBytes().bytes
        file.writeBytes(elsewhere)
        onMain { session.saveEntry(groupId, draft(id, "Lost Edit")) }
        waitUntil { session.saveError.value != null }
        assertEquals("The file changed outside Oxkey. Reopen it.", session.saveError.value)
        assertTrue(file.readBytes().contentEquals(elsewhere))
    }

    /** Another app saves [title] into the file, from a copy of what Oxkey opened. */
    private fun anotherAppAdds(title: String) {
        val theirs = Vault.openBytes(file.readBytes(), "weakbox-test", null)
        theirs.saveEntry(theirs.root().id, draft(null, title))
        file.writeBytes(theirs.exportBytes().bytes)
    }

    @Test
    fun aFileChangedElsewhereIsMergedAndSaved() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        anotherAppAdds("Elsewhere")
        onMain { session.saveEntry(groupId, draft(id, "Mine")) }
        waitUntil { !session.unsaved.value && fileHas("Mine") }
        assertEquals(null, session.saveError.value)
        assertTrue("both edits are in the file", fileHas("Mine") && fileHas("Elsewhere"))
        assertTrue("the open vault shows the other app's entry", session.search("Elsewhere").isNotEmpty())
        assertEquals(false, session.unsaved.value)
    }

    @Test
    fun theSessionKeepsSavingAfterAMerge() {
        val id = session.search("Bank").single().id
        val groupId = session.entry(id)!!.groupId
        anotherAppAdds("Elsewhere")
        onMain { session.saveEntry(groupId, draft(id, "First")) }
        waitUntil { !session.unsaved.value && fileHas("First") }
        onMain { session.saveEntry(groupId, draft(id, "Second")) }
        waitUntil { !session.unsaved.value && fileHas("Second") }
        assertEquals(null, session.saveError.value)
        assertTrue(fileHas("Second") && fileHas("Elsewhere"))
    }

    private fun fileGroups(): List<String> {
        fun names(g: uniffi.oxkey_core.GroupNode): List<String> = listOf(g.name) + g.children.flatMap(::names)
        return names(Vault.openBytes(file.readBytes(), "weakbox-test", null).root())
    }

    @Test
    fun newGroupIsWrittenToTheFile() {
        val root = (session.state.value as SessionState.Unlocked).root.id
        var id = ""
        onMain { id = session.createGroup(root, "Fresh Group") }
        waitUntil { "Fresh Group" in fileGroups() }
        assertTrue("Fresh Group" in fileGroups())
        assertTrue((session.state.value as SessionState.Unlocked).root.children.any { it.id == id })
    }

    @Test
    fun renamedGroupIsWrittenToTheFile() {
        val group = (session.state.value as SessionState.Unlocked).root.children.first { it.name == "Email" }
        onMain { session.renameGroup(group.id, "Mail Renamed") }
        waitUntil { "Mail Renamed" in fileGroups() }
        assertTrue("Mail Renamed" in fileGroups())
        assertTrue("Email" !in fileGroups())
    }

    @Test
    fun deletedGroupMovesToTheRecycleBin() {
        val group = (session.state.value as SessionState.Unlocked).root.children.first { it.name == "Email" }
        onMain { session.deleteGroup(group.id) }
        waitUntil { !session.unsaved.value && Vault.openBytes(file.readBytes(), "weakbox-test", null).recycleBinId() != null }
        val reopened = Vault.openBytes(file.readBytes(), "weakbox-test", null)
        val bin = reopened.root().children.first { it.id == reopened.recycleBinId() }
        assertTrue(bin.children.any { it.name == "Email" })
    }
}
