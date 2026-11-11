package dev.oxkey

import android.content.Context
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.allEntries
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

/** Adding, reading and removing an attachment through the session, with the history growing each time. */
class AttachmentsSessionTest {
    @get:Rule val rule = createComposeRule()

    private lateinit var session: VaultSession
    private lateinit var entryId: String

    @Before
    fun setUp() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        rule.runOnUiThread {
            session = VaultSession(DatabaseStore(context))
            session.chooseDatabase(TestFixtures.copy("kdbx4-password.kdbx"))
            session.unlock("weakbox-test")
        }
        rule.waitUntil(20_000) { session.state.value is SessionState.Unlocked }
        val unlocked = session.state.value as SessionState.Unlocked
        entryId = allEntries(unlocked.root, unlocked.recycleBinId).first().id
    }

    @Test
    fun anAttachmentCanBeAddedReadAndRemoved() {
        val data = "hello, attachment".toByteArray()
        val before = session.history(entryId).size
        rule.runOnUiThread { session.addAttachment(entryId, "note.txt", data) }
        assertTrue(session.entry(entryId)!!.attachments.any { it.name == "note.txt" && it.size == data.size.toULong() })
        assertArrayEquals(data, session.attachment(entryId, "note.txt"))
        assertEquals(before + 1, session.history(entryId).size)

        rule.runOnUiThread { session.removeAttachment(entryId, "note.txt") }
        assertTrue(session.entry(entryId)!!.attachments.none { it.name == "note.txt" })
        assertNull(session.attachment(entryId, "note.txt"))
        assertEquals(before + 2, session.history(entryId).size)
    }

    @Test
    fun anAttachmentWithTheSameNameIsReplaced() {
        rule.runOnUiThread {
            session.addAttachment(entryId, "a.bin", byteArrayOf(1, 2, 3))
            session.addAttachment(entryId, "a.bin", byteArrayOf(9))
        }
        assertEquals(1, session.entry(entryId)!!.attachments.count { it.name == "a.bin" })
        assertArrayEquals(byteArrayOf(9), session.attachment(entryId, "a.bin"))
    }
}
