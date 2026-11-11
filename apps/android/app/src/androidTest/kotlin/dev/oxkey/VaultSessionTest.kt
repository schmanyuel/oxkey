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
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class VaultSessionTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext
    private lateinit var store: DatabaseStore

    @Before
    fun setUp() {
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        context.getSharedPreferences("oxkey-keyfile", Context.MODE_PRIVATE).edit().clear().commit()
        store = DatabaseStore(context)
    }

    private fun copy(asset: String): Uri {
        val file = File(context.cacheDir, asset)
        instrumentation.context.assets.open(asset).use { input -> file.outputStream().use { input.copyTo(it) } }
        return Uri.fromFile(file)
    }

    private fun session(): VaultSession {
        var s: VaultSession? = null
        instrumentation.runOnMainSync { s = VaultSession(store) }
        return s!!
    }

    private fun VaultSession.onMain(block: VaultSession.() -> Unit) = instrumentation.runOnMainSync { block() }

    private fun VaultSession.awaitSettled(): SessionState = runBlocking {
        withTimeout(20_000) { state.first { it !is SessionState.Unlocking } }
    }

    @Test
    fun unlockWithPasswordShowsTree() {
        val s = session()
        s.onMain { chooseDatabase(copy("kdbx4-password.kdbx")); unlock("weakbox-test") }
        val state = s.awaitSettled()
        assertTrue(state is SessionState.Unlocked)
        assertTrue((state as SessionState.Unlocked).root.children.any { it.name == "Email" })
    }

    @Test
    fun databaseNameIsFileNameWithoutExtension() {
        val s = session()
        s.onMain { chooseDatabase(copy("kdbx4-password.kdbx")) }
        assertEquals("kdbx4-password", s.databaseName.value)
    }

    @Test
    fun wrongPasswordKeepsLockedWithMessage() {
        val s = session()
        s.onMain { chooseDatabase(copy("kdbx4-password.kdbx")); unlock("nope") }
        assertEquals(SessionState.Locked, s.awaitSettled())
        assertEquals("Wrong password or key file", s.errorMessage.value)
    }

    @Test
    fun garbageShowsInvalidFile() {
        val s = session()
        s.onMain { chooseDatabase(copy("garbage.kdbx")); unlock("weakbox-test") }
        assertEquals(SessionState.Locked, s.awaitSettled())
        assertEquals("Not a valid KeePass database", s.errorMessage.value)
    }

    @Test
    fun keyFileDatabaseUnlocksWithKeyFile() {
        val s = session()
        s.onMain {
            chooseDatabase(copy("kdbx4-keyfile.kdbx"))
            chooseKeyFile(copy("test.keyx"))
            unlock("weakbox-test")
        }
        assertTrue(s.awaitSettled() is SessionState.Unlocked)
    }

    @Test
    fun missingKeyFileIsWrongCredentials() {
        val s = session()
        s.onMain { chooseDatabase(copy("kdbx4-keyfile.kdbx")); unlock("weakbox-test") }
        assertEquals(SessionState.Locked, s.awaitSettled())
        assertEquals("Wrong password or key file", s.errorMessage.value)
    }

    @Test
    fun lockClearsState() {
        val s = session()
        s.onMain { chooseDatabase(copy("kdbx4-password.kdbx")); unlock("weakbox-test") }
        val id = (s.awaitSettled() as SessionState.Unlocked).root.children.first().entries
            .ifEmpty { listOf() }.firstOrNull()?.id ?: s.search("Bank").first().id
        s.onMain { lock() }
        assertEquals(SessionState.Locked, s.state.value)
        assertNull(s.entry(id))
        assertTrue(s.search("Bank").isEmpty())
    }

    @Test
    fun staleUnlockIsDiscarded() {
        val s = session()
        s.onMain { chooseDatabase(copy("kdbx4-password.kdbx")); unlock("weakbox-test"); lock() }
        Thread.sleep(3_000)
        assertEquals(SessionState.Locked, s.state.value)
        assertTrue(s.search("Bank").isEmpty())
    }

    @Test
    fun revokedUriIsForgotten() {
        val uri = copy("kdbx4-password.kdbx")
        store.remember(uri)
        assertEquals(uri, store.lastUri())
        File(uri.path!!).delete()
        assertNull(store.lastUri())
    }

    @Test
    fun failedUnlockCallsOnFailed() {
        val s = session()
        var failed = false
        var error: Throwable? = null
        s.onMain { chooseDatabase(copy("kdbx4-password.kdbx")); unlock("nope", onFailed = { failed = true; error = it }) }
        s.awaitSettled()
        assertTrue(failed)
        assertTrue(error is uniffi.oxkey_core.VaultException.WrongCredentials)
    }

    @Test
    fun choosingAnotherDatabaseCancelsAnUnlockInFlight() {
        val s = session()
        s.onMain {
            chooseDatabase(copy("kdbx4-password.kdbx"))
            unlock("weakbox-test")
            chooseDatabase(copy("kdbx3.kdbx"))
        }
        Thread.sleep(3_000)
        assertEquals(SessionState.Locked, s.state.value)
        assertEquals("kdbx3", s.databaseName.value)
    }

    @Test
    fun theKeyFileThatOpenedTheDatabaseIsRestoredAfterARestart() {
        val db = copy("kdbx4-keyfile.kdbx")
        val first = session()
        first.onMain {
            chooseDatabase(db)
            chooseKeyFile(copy("test.keyx"))
            unlock("weakbox-test")
        }
        assertTrue(first.awaitSettled() is SessionState.Unlocked)

        // a new session (the app was closed and opened again) knows the key file without it being picked again
        val second = session()
        assertEquals(true, second.hasKeyFile.value)
        assertEquals("test.keyx", second.keyFileName.value)
        second.onMain { unlock("weakbox-test") }
        assertTrue(second.awaitSettled() is SessionState.Unlocked)
    }

    @Test
    fun anotherDatabaseDoesNotInheritTheRememberedKeyFile() {
        val s = session()
        s.onMain {
            chooseDatabase(copy("kdbx4-keyfile.kdbx"))
            chooseKeyFile(copy("test.keyx"))
            unlock("weakbox-test")
        }
        assertTrue(s.awaitSettled() is SessionState.Unlocked)
        s.onMain { chooseDatabase(copy("kdbx4-password.kdbx")) }
        assertEquals(false, s.hasKeyFile.value)
        assertNull(s.keyFileName.value)
    }

    @Test
    fun recentDatabasesListTheOthersMostRecentFirst() {
        val a = copy("kdbx4-password.kdbx")
        val b = copy("kdbx4-keyfile.kdbx")
        val c = copy("kdbx3.kdbx")
        val s = session()
        s.onMain { chooseDatabase(a); chooseDatabase(b); chooseDatabase(c) }
        assertEquals(listOf(b, a), s.recentDatabases().map { it.uri })
        assertEquals(listOf("kdbx4-keyfile", "kdbx4-password"), s.recentDatabases().map { it.name })
        // choosing one moves it to the front and takes the chosen one out of the list
        s.onMain { chooseDatabase(a) }
        assertEquals(listOf(c, b), s.recentDatabases().map { it.uri })
    }

    @Test
    fun aRecentDatabaseThatIsGoneDropsOut() {
        val a = copy("kdbx4-password.kdbx")
        val b = copy("kdbx3.kdbx")
        val s = session()
        s.onMain { chooseDatabase(a); chooseDatabase(b) }
        assertEquals(listOf(a), s.recentDatabases().map { it.uri })
        File(a.path!!).delete()
        assertEquals(emptyList<Uri>(), s.recentDatabases().map { it.uri })
    }

    @Test
    fun eachDatabaseKeepsItsOwnKeyFile() {
        val withKey = copy("kdbx4-keyfile.kdbx")
        val s = session()
        s.onMain {
            chooseDatabase(withKey)
            chooseKeyFile(copy("test.keyx"))
            unlock("weakbox-test")
        }
        assertTrue(s.awaitSettled() is SessionState.Unlocked)
        // unlocking another database must not make the first one lose its key file
        s.onMain { lock(); chooseDatabase(copy("kdbx4-password.kdbx")); unlock("weakbox-test") }
        assertTrue(s.awaitSettled() is SessionState.Unlocked)
        assertEquals(false, s.hasKeyFile.value)
        s.onMain { lock(); chooseDatabase(withKey) }
        assertEquals(true, s.hasKeyFile.value)
        s.onMain { unlock("weakbox-test") }
        assertTrue(s.awaitSettled() is SessionState.Unlocked)
    }

    @Test
    fun theSingleKeyFileEntryOfEarlierVersionsMovesOver() {
        val db = copy("kdbx4-keyfile.kdbx")
        val key = copy("test.keyx")
        context.getSharedPreferences("oxkey-keyfile", Context.MODE_PRIVATE).edit()
            .putString("database", db.toString()).putString("key-file", key.toString()).putBoolean("passwordless", false)
            .commit()
        val keyFiles = dev.oxkey.session.KeyFileStore(context)
        assertEquals(key, keyFiles.keyFileUri(db))
        assertEquals(false, keyFiles.passwordless(db))
        assertNull(keyFiles.keyFileUri(copy("kdbx3.kdbx")))
    }

    @Test
    fun databaseKeyAndKeyFileAreObservable() {
        val s = session()
        assertNull(s.databaseKey.value)
        val db = copy("kdbx4-keyfile.kdbx")
        s.onMain { chooseDatabase(db) }
        assertEquals(db.toString(), s.databaseKey.value)
        assertEquals(false, s.hasKeyFile.value)
        s.onMain { chooseKeyFile(copy("test.keyx")) }
        assertEquals(true, s.hasKeyFile.value)
    }
}
