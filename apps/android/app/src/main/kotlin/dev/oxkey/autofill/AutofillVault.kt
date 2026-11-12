package dev.oxkey.autofill

import android.net.Uri
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.KeyFileStore
import dev.oxkey.ui.allEntries
import uniffi.oxkey_core.EntryDetail
import uniffi.oxkey_core.EntrySummary
import uniffi.oxkey_core.Vault

/**
 * The vault side of a fill request. The service keeps nothing unlocked: every fill opens its own
 * copy of the remembered database (like the Mac AutoFill extension) and closes it when done.
 * A key file is read from its remembered URI for each open and wiped right after (see `KeyFileStore`).
 */
class AutofillVault(private val store: DatabaseStore) {
    private val keyFiles = KeyFileStore(store.context)

    /** Whether the database needs a remembered key file. */
    fun hasKeyFile(uri: Uri): Boolean = keyFiles.has(uri)

    /** Whether the database opens with the key file alone (no master password). */
    fun keyFileOnly(uri: Uri): Boolean = keyFiles.passwordless(uri)

    /** The database Oxkey remembers, or null. */
    fun database(): Uri? = store.lastUri()

    /**
     * Opens [uri] with the master password (empty for a key-file-only database) and the remembered key file.
     * Throws `VaultException.WrongCredentials` for wrong ones, `KeyFileMissing` when the key file is gone. Close the result.
     */
    fun open(uri: Uri, password: String): Vault {
        val key = keyFiles.read(uri)
        try {
            return Vault.openBytes(store.read(uri), password, key)
        } finally {
            key?.fill(0)
        }
    }

    /**
     * The entries to offer for a web page on [webDomain]; the core decides what matches (same host or
     * parent domain; the scheme of the entry does not matter). That the page is https is checked earlier,
     * in `FormParser`. Entries with neither a username nor a password are left out.
     */
    fun matches(vault: Vault, webDomain: String): List<EntryDetail> =
        details(vault, vault.entriesForUrl("https://$webDomain"))

    /**
     * The entries for a native app: those whose URL is `androidapp://<packageName>` (exact package, see the
     * core), then those for a site the app has verified App Links for ([linkedHosts], see `verifiedHosts`).
     */
    fun matchesApp(vault: Vault, packageName: String, linkedHosts: List<String> = emptyList()): List<EntryDetail> =
        details(
            vault,
            (vault.entriesForAndroidApp(packageName) + linkedHosts.flatMap { vault.entriesForUrl("https://$it") })
                .distinctBy { it.id },
        )

    /**
     * Every login outside the recycle bin (no passwords), for picking one by hand when none matches
     * the page or the user wants another. A `save_only` database is never offered for filling.
     */
    fun all(vault: Vault): List<EntrySummary> =
        if (vault.saveOnly()) emptyList() else allEntries(vault.root(), vault.recycleBinId())

    /** The entry [id], or null when it is gone. */
    fun detail(vault: Vault, id: String): EntryDetail? = runCatching { vault.entry(id) }.getOrNull()

    private fun details(vault: Vault, found: List<EntrySummary>): List<EntryDetail> =
        found.mapNotNull { runCatching { vault.entry(it.id) }.getOrNull() }
            .filter { it.username.isNotEmpty() || it.password.isNotEmpty() }
}

/** Whether [fields] together contain every whitespace-separated word of [query], case-insensitively. A blank query matches. */
internal fun matchesQuery(query: String, vararg fields: String): Boolean {
    val hay = fields.joinToString("\n").lowercase()
    return query.split(Regex("\\s+")).filter { it.isNotEmpty() }.all { it.lowercase() in hay }
}

/** The entries whose title, username or URL match [query] (see [matchesQuery]). */
internal fun filterEntries(entries: List<EntrySummary>, query: String): List<EntrySummary> =
    entries.filter { matchesQuery(query, it.title, it.username, it.url) }
