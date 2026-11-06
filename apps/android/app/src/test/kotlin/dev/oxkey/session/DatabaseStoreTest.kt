package dev.oxkey.session

import java.io.FileNotFoundException
import java.io.IOException
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DatabaseStoreTest {
    @Test
    fun missingFileOrRevokedAccessMeansGone() {
        assertTrue(isGone(FileNotFoundException()))
        assertTrue(isGone(SecurityException()))
    }

    @Test
    fun otherFailuresAreNotProofTheDatabaseIsGone() {
        assertFalse(isGone(IOException("provider offline")))
        assertFalse(isGone(IllegalStateException()))
    }
}
