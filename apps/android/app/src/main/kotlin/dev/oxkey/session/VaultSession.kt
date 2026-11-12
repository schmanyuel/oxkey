package dev.oxkey.session

import android.net.Uri
import java.io.IOException
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.oxkey_core.EncryptionSettings
import uniffi.oxkey_core.EntryDetail
import uniffi.oxkey_core.EntryDraft
import uniffi.oxkey_core.EntryIcon
import uniffi.oxkey_core.EntrySummary
import uniffi.oxkey_core.GroupNode
import uniffi.oxkey_core.HistoryVersion
import uniffi.oxkey_core.LoginCheck
import uniffi.oxkey_core.LoginDraft
import uniffi.oxkey_core.LoginSaved
import uniffi.oxkey_core.Vault
import uniffi.oxkey_core.VaultException

sealed interface SessionState {
    data object Locked : SessionState
    data object Unlocking : SessionState
    data class Unlocked(val root: GroupNode, val recycleBinId: String?) : SessionState
}

/** A database opened before, for switching to it on the lock screen. */
data class RecentDatabase(val uri: Uri, val name: String)

/** The single owner of vault state. Android's view of the Mac app's `VaultSession`. */
class VaultSession(
    private val store: DatabaseStore,
    private val saver: FileSaver = FileSaver(store.context),
) : ViewModel() {
    private val _state = MutableStateFlow<SessionState>(SessionState.Locked)
    val state: StateFlow<SessionState> = _state

    private val _errorMessage = MutableStateFlow<String?>(null)
    val errorMessage: StateFlow<String?> = _errorMessage

    private val _databaseName = MutableStateFlow<String?>(null)
    val databaseName: StateFlow<String?> = _databaseName

    private val _keyFileName = MutableStateFlow<String?>(null)
    val keyFileName: StateFlow<String?> = _keyFileName

    /** Identifies the chosen database for per-database secrets (the fingerprint item). */
    private val _databaseKey = MutableStateFlow<String?>(null)
    val databaseKey: StateFlow<String?> = _databaseKey

    private val _hasKeyFile = MutableStateFlow(false)
    val hasKeyFile: StateFlow<Boolean> = _hasKeyFile

    /** The open database may be changed: its file is writable. */
    private val _canEdit = MutableStateFlow(false)
    val canEdit: StateFlow<Boolean> = _canEdit

    /** Edits that are not in the file yet. */
    private val _unsaved = MutableStateFlow(false)
    val unsaved: StateFlow<Boolean> = _unsaved

    /** Why the last save failed, until one succeeds. */
    private val _saveError = MutableStateFlow<String?>(null)
    val saveError: StateFlow<String?> = _saveError

    private val keyFiles = KeyFileStore(store.context)
    private var database: Uri? = null
    private var keyFile: Uri? = null
    private var vault: Vault? = null

    /** SHA-256 of the file as Oxkey last read or wrote it; a save refuses if the file differs. */
    private var knownHash = ""
    private val saveMutex = Mutex()

    /** Bumped by every unlock and lock: a result from an older attempt is dropped. */
    private var attempt = 0

    init {
        store.lastUri()?.let(::select)
    }

    fun chooseDatabase(uri: Uri) {
        cancelUnlock()
        store.remember(uri)
        select(uri)
        _errorMessage.value = null
    }

    /** The databases opened before without the current one, most recent first. Reads files: not on the main thread. */
    fun recentDatabases(): List<RecentDatabase> =
        store.recent().filter { it != database }.map { RecentDatabase(it, store.displayName(it)) }

    fun chooseKeyFile(uri: Uri?) {
        cancelUnlock()
        keyFile = uri
        _hasKeyFile.value = uri != null
        _keyFileName.value = uri?.let(store::displayName)
    }

    /** Runs [onUnlocked] or [onFailed] on the main thread once the attempt ended (not when it was cancelled). */
    fun unlock(password: String, onFailed: (Throwable) -> Unit = {}, onUnlocked: () -> Unit = {}) {
        val uri = database ?: return
        val key = keyFile
        val token = ++attempt
        _state.value = SessionState.Unlocking
        _errorMessage.value = null
        viewModelScope.launch {
            val opened = withContext(Dispatchers.Default) {
                runCatching {
                    val bytes = store.read(uri)
                    Vault.openBytes(bytes, password, key?.let(store::read)) to sha256(bytes)
                }
            }
            if (token != attempt) {
                opened.getOrNull()?.first?.close()
                return@launch
            }
            opened.onSuccess { (opened, hash) ->
                vault = opened
                knownHash = hash
                keyFiles.remember(uri, key, password.isEmpty())
                _canEdit.value = saver.canWrite(uri)
                _unsaved.value = false
                _saveError.value = null
                _state.value = SessionState.Unlocked(opened.root(), opened.recycleBinId())
                onUnlocked()
            }.onFailure {
                _errorMessage.value = message(it)
                _state.value = SessionState.Locked
                onFailed(it)
            }
        }
    }

    /** Whether the open database is marked save only: Autofill and the browser never get logins from it. */
    fun saveOnly(): Boolean = vault?.saveOnly() == true

    /** Marks or unmarks the open database as save only; the flag is part of the file, so it is saved at once. */
    fun setSaveOnly(on: Boolean) {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        v.setSaveOnly(on)
        edited(v)
    }

    /** How the open database is encrypted; null while locked. */
    fun encryptionSettings(): EncryptionSettings? = vault?.encryptionSettings()

    /** True while the database is KDBX 3.1, which has no Argon2 (saving it from the Mac upgrades it). */
    fun needsFormatUpgrade(): Boolean = vault?.needsFormatUpgrade() == true

    /**
     * Re-encrypts the database with [settings] and writes the file (the key derivation runs here, so call
     * it off the main thread). Returns an error text, null on success; on failure the old settings stay.
     */
    suspend fun changeEncryption(settings: EncryptionSettings): String? {
        val v = vault ?: return null
        val uri = database ?: return null
        val token = attempt
        return withContext(Dispatchers.Default) {
            val previous = try {
                v.setEncryptionUnsaved(settings)
            } catch (e: Exception) {
                return@withContext message(e)
            }
            try {
                saveNow(v, uri)
                if (token == attempt) _saveError.value = null
                null
            } catch (e: Exception) {
                runCatching { v.setEncryptionUnsaved(previous) }
                saveMessage(e)
            } finally {
                if (token == attempt) _unsaved.value = runCatching { v.isDirty() }.getOrDefault(false)
            }
        }
    }

    fun showError(text: String) {
        _errorMessage.value = text
    }

    /** Locks at once; changes not yet in the file are saved in the background first. */
    fun lock() {
        attempt++
        val closing = vault
        vault = null
        _state.value = SessionState.Locked
        _errorMessage.value = null
        _canEdit.value = false
        _unsaved.value = false
        _saveError.value = null
        val uri = database
        if (closing == null || uri == null) return
        viewModelScope.launch(Dispatchers.Default) {
            try {
                saveNow(closing, uri)
            } catch (e: Exception) {
                _errorMessage.value = "Your last changes could not be saved: ${saveMessage(e)}"
            } finally {
                closing.close()
            }
        }
    }

    fun entry(id: String): EntryDetail? = vault?.let { v -> runCatching { v.entry(id) }.getOrNull() }

    /** The data of an attachment, or null. The caller overwrites the array when done. */
    fun attachment(entryId: String, name: String): ByteArray? =
        vault?.let { v -> runCatching { v.attachment(entryId, name) }.getOrNull() }

    /** Attaches [data] as [name]; an attachment of that name is replaced. The previous version goes into the history. */
    fun addAttachment(entryId: String, name: String, data: ByteArray) {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        v.addAttachment(entryId, name, data)
        edited(v)
    }

    /** Removes an attachment; it stays in the entry's history. */
    fun removeAttachment(entryId: String, name: String) {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        v.removeAttachment(entryId, name)
        edited(v)
    }

    /** The PNG bytes of a custom icon, or null. */
    fun customIcon(id: String): ByteArray? = vault?.let { v -> runCatching { v.customIcon(id) }.getOrNull() }

    fun search(query: String): List<EntrySummary> = vault?.search(query).orEmpty()

    /** Creates ([EntryDraft.id] null) or changes an entry; returns its id. Saves in the background. */
    fun saveEntry(groupId: String, draft: EntryDraft): String {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        val id = v.saveEntry(groupId, draft)
        edited(v)
        return id
    }

    /** What to ask after a login form was submitted (see `Vault.checkLogin`); `InvalidOperation` for an unusable URL. */
    fun checkLogin(url: String, username: String, password: String): LoginCheck {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        return v.checkLogin(url, username, password, null)
    }

    /**
     * Saves a submitted login through the same guarded save as every edit, and returns when it is in
     * the file (or throws why it is not). Unlike [saveEntry] it does not save in the background: the
     * caller's screen may close right after.
     */
    suspend fun saveLogin(login: LoginDraft): LoginSaved {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        val uri = database ?: throw IllegalStateException("No database")
        if (!_canEdit.value) throw IOException("This database is read-only.")
        val saved = v.saveLogin(login)
        if (saved is LoginSaved.Unchanged) return saved
        _state.value = SessionState.Unlocked(v.root(), v.recycleBinId())
        _unsaved.value = true
        try {
            withContext(Dispatchers.Default) { saveNow(v, uri) }
        } finally {
            _unsaved.value = runCatching { v.isDirty() }.getOrDefault(false)
        }
        return saved
    }

    /** The entry's older versions, oldest first. */
    fun history(id: String): List<HistoryVersion> = vault?.let { v -> runCatching { v.entryHistory(id) }.getOrNull() }.orEmpty()

    /** Makes history version [index] the current one; the current version goes into the history first. */
    fun restoreVersion(id: String, index: UInt) {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        v.restoreVersion(id, index)
        edited(v)
    }

    /** True when deleting [id] cannot be undone: it is in the recycle bin already, or there is none. */
    fun deletesPermanently(id: String): Boolean = vault?.deletesPermanently(id) ?: false

    /** Moves the entry to the recycle bin, or deletes it for good when it is in there. */
    fun deleteEntry(id: String) {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        v.deleteEntry(id)
        edited(v)
    }

    /** Adds an empty group under [parentId]; returns its id. */
    fun createGroup(parentId: String, name: String): String {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        val id = v.createGroup(parentId, name)
        edited(v)
        return id
    }

    fun renameGroup(id: String, name: String) {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        v.renameGroup(id, name)
        edited(v)
    }

    /** Gives the group the KeePass built-in icon number [index] (0 to 68). Groups cannot take custom images. */
    fun setGroupIcon(id: String, index: UInt) {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        v.setGroupIcon(id, EntryIcon.Builtin(index))
        edited(v)
    }

    /** Moves the group with its content into the group [targetId]. The core refuses the recycle bin and a group's own subtree. */
    fun moveGroup(id: String, targetId: String) {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        v.moveToGroup(id, targetId)
        edited(v)
    }

    /** Moves the group with its content to the recycle bin, or deletes it for good when it is in there ([deletesPermanently]). */
    fun deleteGroup(id: String) {
        val v = vault ?: throw IllegalStateException("The vault is locked")
        v.deleteGroup(id)
        edited(v)
    }

    override fun onCleared() {
        vault?.close()
    }

    private fun edited(v: Vault) {
        _state.value = SessionState.Unlocked(v.root(), v.recycleBinId())
        _unsaved.value = true
        val uri = database ?: return
        viewModelScope.launch(Dispatchers.Default) {
            try {
                saveNow(v, uri)
                _saveError.value = null
            } catch (e: Exception) {
                _saveError.value = saveMessage(e)
            } finally {
                _unsaved.value = runCatching { v.isDirty() }.getOrDefault(false)
            }
        }
    }

    /**
     * One save at a time; edits made while it runs leave the vault dirty and are saved by the next one.
     * If another app changed the file meanwhile, its version is merged into the open vault (the core
     * decides whether that is safe) and the merged result is written; otherwise the save refuses.
     */
    private suspend fun saveNow(v: Vault, uri: Uri) {
        saveMutex.withLock {
            if (!v.isDirty()) return@withLock
            try {
                write(v, uri)
            } catch (e: FileSaver.Conflict) {
                merge(v, uri)
                write(v, uri)
            }
        }
    }

    private fun write(v: Vault, uri: Uri) {
        val exported = v.exportBytes()
        knownHash = saver.write(uri, exported.bytes, knownHash)
        v.markSaved(exported.generation)
    }

    /** Merges the file as it is now into the open vault and shows the result. */
    private fun merge(v: Vault, uri: Uri) {
        val theirs = saver.read(uri)
        try {
            v.mergeBytes(theirs)
        } catch (e: VaultException.ChangedOnDisk) {
            throw FileSaver.Conflict()
        }
        knownHash = sha256(theirs)
        _state.value = SessionState.Unlocked(v.root(), v.recycleBinId())
    }

    private fun saveMessage(e: Exception): String =
        if (e is FileSaver.Conflict) e.message.orEmpty() else "Could not save: ${e.localizedMessage ?: e.javaClass.simpleName}"

    /** A password typed for the previous choice must not open (or be stored for) the new one. */
    private fun cancelUnlock() {
        attempt++
        if (_state.value is SessionState.Unlocking) _state.value = SessionState.Locked
    }

    private fun select(uri: Uri) {
        database = uri
        _databaseKey.value = uri.toString()
        _databaseName.value = store.displayName(uri)
        // the key file that opened this database last time, so it is not asked for again after a restart; another
        // database has none. A key file that has gone since is reported by the unlock, and can be removed there.
        keyFile = keyFiles.keyFileUri(uri)
        _hasKeyFile.value = keyFile != null
        _keyFileName.value = keyFile?.let(store::displayName)
    }
}
