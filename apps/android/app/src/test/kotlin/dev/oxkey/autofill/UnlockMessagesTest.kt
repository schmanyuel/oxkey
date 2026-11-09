package dev.oxkey.autofill

import dev.oxkey.session.KeyFileMissing
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.oxkey_core.VaultException

class UnlockMessagesTest {
    @Test
    fun aMissingKeyFileIsNotCalledAWrongPassword() {
        assertEquals("Key file not found. Open Oxkey and pick it again.", unlockMessage(KeyFileMissing(), true))
    }

    @Test
    fun wrongCredentialsWithoutAKeyFileHintsAtIt() {
        assertTrue(unlockMessage(VaultException.WrongCredentials(), false).contains("key file"))
        assertEquals("Wrong password or key file.", unlockMessage(VaultException.WrongCredentials(), true))
    }
}
