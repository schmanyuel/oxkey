package dev.oxkey

import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.FileSaver
import dev.oxkey.session.sha256
import java.io.File
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class FileSaverTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val saver = FileSaver(context)
    private lateinit var file: File
    private val original = "original".toByteArray()

    @Before
    fun setUp() {
        file = File(context.cacheDir, "saver.kdbx").apply { writeBytes(original) }
        File(context.filesDir, "backups").deleteRecursively()
    }

    @Test
    fun writesTheBytesAndKeepsABackupOfThePreviousVersion() {
        val uri = android.net.Uri.fromFile(file)
        val hash = saver.write(uri, "new".toByteArray(), sha256(original))
        assertArrayEquals("new".toByteArray(), file.readBytes())
        assertEquals(sha256("new".toByteArray()), hash)
        val backups = File(context.filesDir, "backups").listFiles().orEmpty()
        assertEquals(1, backups.size)
        assertArrayEquals(original, backups.single().readBytes())
    }

    @Test
    fun refusesToOverwriteAFileThatChangedMeanwhile() {
        val uri = android.net.Uri.fromFile(file)
        file.writeBytes("someone else".toByteArray())
        assertThrows(FileSaver.Conflict::class.java) { saver.write(uri, "new".toByteArray(), sha256(original)) }
        assertArrayEquals("someone else".toByteArray(), file.readBytes())
    }

    @Test
    fun plainFilesCountAsWritable() {
        assertTrue(saver.canWrite(android.net.Uri.fromFile(file)))
    }
}
