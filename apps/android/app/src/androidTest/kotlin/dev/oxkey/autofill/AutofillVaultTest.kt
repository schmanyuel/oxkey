package dev.oxkey.autofill

import android.content.Context
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.TestFixtures
import dev.oxkey.session.DatabaseStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import uniffi.oxkey_core.VaultException

class AutofillVaultTest {
    private val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
    private lateinit var store: DatabaseStore
    private lateinit var autofill: AutofillVault

    @Before
    fun setUp() {
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        store = DatabaseStore(context)
        autofill = AutofillVault(store)
    }

    private fun remember() = TestFixtures.copy("kdbx4-password.kdbx").also { store.remember(it) }

    @Test
    fun withoutARememberedDatabaseThereIsNothingToOpen() {
        assertNull(autofill.database())
    }

    @Test
    fun theRememberedDatabaseOpensWithItsPassword() {
        val uri = remember()
        assertEquals(uri, autofill.database())
        autofill.open(uri, "weakbox-test").use { assertTrue(it.search("Bank").isNotEmpty()) }
    }

    @Test(expected = VaultException.WrongCredentials::class)
    fun aWrongPasswordIsRefused() {
        autofill.open(remember(), "not-the-password")
    }

    @Test
    fun entriesMatchTheirDomain() {
        autofill.open(remember(), "weakbox-test").use { v ->
            assertEquals(listOf("Bank Login"), autofill.matches(v, "bank.example").map { it.title })
        }
    }

    @Test
    fun aSubdomainMatchesItsParentDomainEntry() {
        autofill.open(remember(), "weakbox-test").use { v ->
            assertEquals(listOf("Bank Login"), autofill.matches(v, "login.bank.example").map { it.title })
        }
    }

    @Test
    fun lookalikeDomainsMatchNothing() {
        autofill.open(remember(), "weakbox-test").use { v ->
            for (domain in listOf("evilbank.example", "bank.example.evil.com", "example", "")) {
                assertTrue(domain, autofill.matches(v, domain).isEmpty())
            }
        }
    }

    @Test
    fun anEntryThatHasNoUsableCredentialsIsNotOffered() {
        autofill.open(remember(), "weakbox-test").use { v ->
            val root = v.root().id
            v.saveEntry(root, uniffi.oxkey_core.EntryDraft(null, "Empty", "", "", "https://empty.example", "", null, null))
            assertTrue(autofill.matches(v, "empty.example").isEmpty())
        }
    }

    @Test
    fun anAppEntryMatchesItsPackageOnly() {
        autofill.open(remember(), "weakbox-test").use { v ->
            v.saveEntry(v.root().id, uniffi.oxkey_core.EntryDraft(null, "Shop app", "u", "p", "androidapp://com.example.shop", "", null, null))
            assertEquals(listOf("Shop app"), autofill.matchesApp(v, "com.example.shop").map { it.title })
            for (other in listOf("com.example", "com.example.shop.pro", "bank.example", "")) {
                assertTrue(other, autofill.matchesApp(v, other).isEmpty())
            }
            // a web page never reaches an app entry
            assertTrue(autofill.matches(v, "com.example.shop").isEmpty())
        }
    }

    @Test
    fun anAppAlsoGetsTheEntriesOfItsVerifiedSites() {
        autofill.open(remember(), "weakbox-test").use { v ->
            val root = v.root().id
            v.saveEntry(root, uniffi.oxkey_core.EntryDraft(null, "Shop app", "u", "p", "androidapp://com.example.shop", "", null, null))
            v.saveEntry(root, uniffi.oxkey_core.EntryDraft(null, "Shop site", "u", "p", "https://shop.example", "", null, null))
            v.saveEntry(root, uniffi.oxkey_core.EntryDraft(null, "Other site", "u", "p", "https://other.example", "", null, null))
            val titles = autofill.matchesApp(v, "com.example.shop", listOf("shop.example", "www.shop.example")).map { it.title }
            assertEquals(listOf("Shop app", "Shop site"), titles) // no duplicates, the unrelated site stays out
            assertEquals(listOf("Shop app"), autofill.matchesApp(v, "com.example.shop").map { it.title })
        }
    }

    @Test
    fun anAppFindsAnEntryThroughAnAdditionalUrl() {
        autofill.open(remember(), "weakbox-test").use { v ->
            val extra = listOf(uniffi.oxkey_core.CustomField("KP2A_URL_1", "androidapp://com.example.shop", false))
            v.saveEntry(v.root().id, uniffi.oxkey_core.EntryDraft(null, "Shop", "u", "p", "https://shop.example", "", extra, null))
            assertEquals(listOf("Shop"), autofill.matchesApp(v, "com.example.shop").map { it.title })
            assertEquals(listOf("Shop"), autofill.matches(v, "shop.example").map { it.title })
            assertTrue(autofill.matchesApp(v, "com.example.shop.pro").isEmpty())
        }
    }

    @Test
    fun theSchemeOfAnEntryDoesNotDecideTheMatch() {
        // the core matches host and port, like the Mac extension; that the page is https is checked by FormParser
        autofill.open(remember(), "weakbox-test").use { v ->
            v.saveEntry(v.root().id, uniffi.oxkey_core.EntryDraft(null, "Plain", "u", "p", "http://plain.example", "", null, null))
            assertEquals(listOf("Plain"), autofill.matches(v, "plain.example").map { it.title })
        }
    }
}
