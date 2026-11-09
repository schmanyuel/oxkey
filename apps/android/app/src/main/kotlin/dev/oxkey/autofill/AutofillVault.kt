package dev.oxkey.autofill

import android.net.Uri
import dev.oxkey.session.DatabaseStore
import uniffi.oxkey_core.EntryDetail
import uniffi.oxkey_core.EntrySummary
import uniffi.oxkey_core.Vault

/**
 * The vault side of a fill request. The service keeps nothing unlocked: every fill opens its own
 * copy of the remembered database (like the Mac AutoFill extension) and closes it when done.
 * Databases that need a key file are not supported yet: the key file is not stored.
 */
class AutofillVault(private val store: DatabaseStore) {
    /** The database Oxkey remembers, or null. */
    fun database(): Uri? = store.lastUri()

    /** Opens [uri] with the master password. Throws `VaultException.WrongCredentials` for a wrong one. Close the result. */
    fun open(uri: Uri, password: String): Vault = Vault.openBytes(store.read(uri), password, null)

    /**
     * The entries to offer for a web page on [webDomain]; the core decides what matches (same host or
     * parent domain; the scheme of the entry does not matter). That the page is https is checked earlier,
     * in `FormParser`. Entries with neither a username nor a password are left out.
     */
    fun matches(vault: Vault, webDomain: String): List<EntryDetail> =
        details(vault, vault.entriesForUrl("https://$webDomain"))

    /** The entries whose URL is `androidapp://<packageName>` (exact package, see the core). */
    fun matchesApp(vault: Vault, packageName: String): List<EntryDetail> =
        details(vault, vault.entriesForAndroidApp(packageName))

    private fun details(vault: Vault, found: List<EntrySummary>): List<EntryDetail> =
        found.mapNotNull { runCatching { vault.entry(it.id) }.getOrNull() }
            .filter { it.username.isNotEmpty() || it.password.isNotEmpty() }
}
