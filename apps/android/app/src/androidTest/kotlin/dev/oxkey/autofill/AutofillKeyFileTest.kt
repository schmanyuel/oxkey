package dev.oxkey.autofill

import android.content.Context
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.TestFixtures
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.KeyFileMissing
import dev.oxkey.session.KeyFileStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import uniffi.oxkey_core.VaultException

/** Autofill on a database that needs `test.keyx` besides the password `weakbox-test`. */
class AutofillKeyFileTest {
    private val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
    private lateinit var keyFiles: KeyFileStore
    private lateinit var autofill: AutofillVault
    private val db by lazy { TestFixtures.copy("kdbx4-keyfile.kdbx") }

    @Before
    fun setUp() {
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        context.getSharedPreferences("oxkey-keyfile", Context.MODE_PRIVATE).edit().clear().commit()
        val store = DatabaseStore(context)
        store.remember(db)
        keyFiles = KeyFileStore(context)
        autofill = AutofillVault(store)
    }

    @Test
    fun passwordAndRememberedKeyFileOpenTheDatabase() {
        keyFiles.remember(db, TestFixtures.copy("test.keyx"), passwordless = false)
        assertTrue(autofill.hasKeyFile(db))
        assertFalse(autofill.keyFileOnly(db))
        autofill.open(db, "weakbox-test").use { assertTrue(it.search("Bank").isNotEmpty()) }
    }

    @Test(expected = VaultException.WrongCredentials::class)
    fun withoutARememberedKeyFileTheDatabaseStaysClosed() {
        assertNull(keyFiles.read(db))
        autofill.open(db, "weakbox-test")
    }

    @Test(expected = VaultException.WrongCredentials::class)
    fun aWrongPasswordIsRefusedEvenWithTheKeyFile() {
        keyFiles.remember(db, TestFixtures.copy("test.keyx"), passwordless = false)
        autofill.open(db, "not-the-password")
    }

    @Test
    fun aKeyFileThatIsGoneIsReportedAsMissing() {
        val key = TestFixtures.copy("test.keyx")
        keyFiles.remember(db, key, passwordless = false)
        java.io.File(key.path!!).delete()
        try {
            autofill.open(db, "weakbox-test")
            error("expected KeyFileMissing")
        } catch (e: KeyFileMissing) {
            assertEquals("Key file not found. Open Oxkey and pick it again.", unlockMessage(e, true))
        }
    }

    @Test
    fun aKeyFileBelongsToItsDatabaseOnly() {
        keyFiles.remember(db, TestFixtures.copy("test.keyx"), passwordless = true)
        val other = TestFixtures.copy("kdbx4-password.kdbx")
        assertFalse(autofill.hasKeyFile(other))
        assertFalse(autofill.keyFileOnly(other))
        assertNull(keyFiles.read(other))
    }

    @Test
    fun forgettingDropsTheKeyFile() {
        keyFiles.remember(db, TestFixtures.copy("test.keyx"), passwordless = false)
        keyFiles.remember(db, null, passwordless = false)
        assertFalse(autofill.hasKeyFile(db))
    }
}
