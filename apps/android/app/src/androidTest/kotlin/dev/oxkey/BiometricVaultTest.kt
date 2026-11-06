package dev.oxkey

import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.BiometricVault
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class BiometricVaultTest {
    private lateinit var vault: BiometricVault

    @Before
    fun setUp() {
        vault = BiometricVault(InstrumentationRegistry.getInstrumentation().targetContext)
        vault.invalidateAll()
    }

    @Test
    fun noSecretByDefault() {
        assertFalse(vault.hasSecret("content://db/one"))
    }

    @Test
    fun forgetRemovesOnlyThatSecret() {
        vault.putCiphertext("content://db/one", ByteArray(12), ByteArray(16))
        vault.putCiphertext("content://db/two", ByteArray(12), ByteArray(16))
        assertTrue(vault.hasSecret("content://db/one"))
        vault.forget("content://db/one")
        assertFalse(vault.hasSecret("content://db/one"))
        assertTrue(vault.hasSecret("content://db/two"))
    }

    @Test
    fun invalidateAllRemovesEverySecret() {
        vault.putCiphertext("content://db/one", ByteArray(12), ByteArray(16))
        vault.invalidateAll()
        assertFalse(vault.hasSecret("content://db/one"))
    }
}
