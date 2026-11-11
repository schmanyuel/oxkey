package dev.oxkey.ui

import java.io.ByteArrayInputStream
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AttachmentsTest {
    @Test
    fun aFileUpToTheLimitIsReadWhole() {
        val data = ByteArray(200_000) { (it % 251).toByte() }
        assertArrayEquals(data, readLimited(ByteArrayInputStream(data), data.size))
        assertEquals(0, readLimited(ByteArrayInputStream(ByteArray(0)), 10)?.size)
    }

    @Test
    fun aFileOverTheLimitIsRefusedWithoutReadingItAll() {
        val stream = object : java.io.InputStream() {
            var served = 0L
            override fun read(): Int = 0.also { served++ }
            override fun read(b: ByteArray, off: Int, len: Int): Int = len.also { served += it }
        }
        assertNull(readLimited(stream, 100_000))
        // it stopped soon after the limit instead of draining an endless stream
        assertEquals(true, stream.served < 300_000)
    }
}
