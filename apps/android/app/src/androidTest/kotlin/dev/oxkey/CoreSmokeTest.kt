package dev.oxkey

import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.assertThrows
import org.junit.Test
import uniffi.oxkey_core.Vault
import uniffi.oxkey_core.VaultException

class CoreSmokeTest {
    private fun asset(name: String): ByteArray =
        InstrumentationRegistry.getInstrumentation().context.assets.open(name).use { it.readBytes() }

    @Test
    fun opensFixtureAndListsTree() {
        val vault = Vault.openBytes(asset("kdbx4-password.kdbx"), "weakbox-test", null)
        val names = vault.root().children.map { it.name }
        assertTrue(names.containsAll(listOf("Email", "Banking")))
        assertEquals("Bank Login", vault.search("Bank").single().title)
    }

    @Test
    fun wrongPasswordFails() {
        assertThrows(VaultException.WrongCredentials::class.java) {
            Vault.openBytes(asset("kdbx4-password.kdbx"), "nope", null)
        }
    }

    @Test
    fun garbageIsInvalidFile() {
        assertThrows(VaultException.InvalidFile::class.java) {
            Vault.openBytes(asset("garbage.kdbx"), "weakbox-test", null)
        }
    }
}
