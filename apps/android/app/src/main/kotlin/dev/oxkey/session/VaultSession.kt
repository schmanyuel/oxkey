package dev.oxkey.session

import android.net.Uri
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.oxkey_core.EntryDetail
import uniffi.oxkey_core.EntrySummary
import uniffi.oxkey_core.GroupNode
import uniffi.oxkey_core.Vault

sealed interface SessionState {
    data object Locked : SessionState
    data object Unlocking : SessionState
    data class Unlocked(val root: GroupNode, val recycleBinId: String?) : SessionState
}

/** The single owner of vault state. Android's view of the Mac app's `VaultSession`. */
class VaultSession(private val store: DatabaseStore) : ViewModel() {
    private val _state = MutableStateFlow<SessionState>(SessionState.Locked)
    val state: StateFlow<SessionState> = _state

    private val _errorMessage = MutableStateFlow<String?>(null)
    val errorMessage: StateFlow<String?> = _errorMessage

    private val _databaseName = MutableStateFlow<String?>(null)
    val databaseName: StateFlow<String?> = _databaseName

    private val _keyFileName = MutableStateFlow<String?>(null)
    val keyFileName: StateFlow<String?> = _keyFileName

    private var database: Uri? = null
    private var keyFile: Uri? = null

    /** Identifies the chosen database for per-database secrets (the fingerprint item). */
    private val _databaseKey = MutableStateFlow<String?>(null)
    val databaseKey: StateFlow<String?> = _databaseKey

    private val _hasKeyFile = MutableStateFlow(false)
    val hasKeyFile: StateFlow<Boolean> = _hasKeyFile
    private var vault: Vault? = null

    /** Bumped by every unlock and lock: a result from an older attempt is dropped. */
    private var attempt = 0

    init {
        store.lastUri()?.let(::select)
    }

    fun chooseDatabase(uri: Uri) {
        cancelUnlock()
        store.remember(uri)
        select(uri)
        keyFile = null
        _hasKeyFile.value = false
        _keyFileName.value = null
        _errorMessage.value = null
    }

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
                runCatching { Vault.openBytes(store.read(uri), password, key?.let(store::read)) }
            }
            if (token != attempt) {
                opened.getOrNull()?.close()
                return@launch
            }
            opened.onSuccess {
                vault = it
                _state.value = SessionState.Unlocked(it.root(), it.recycleBinId())
                onUnlocked()
            }.onFailure {
                _errorMessage.value = message(it)
                _state.value = SessionState.Locked
                onFailed(it)
            }
        }
    }

    fun showError(text: String) {
        _errorMessage.value = text
    }

    fun lock() {
        attempt++
        vault?.close()
        vault = null
        _state.value = SessionState.Locked
        _errorMessage.value = null
    }

    fun entry(id: String): EntryDetail? = vault?.let { v -> runCatching { v.entry(id) }.getOrNull() }

    /** The PNG bytes of a custom icon, or null. */
    fun customIcon(id: String): ByteArray? = vault?.let { v -> runCatching { v.customIcon(id) }.getOrNull() }

    fun search(query: String): List<EntrySummary> = vault?.search(query).orEmpty()

    override fun onCleared() {
        vault?.close()
    }

    /** A password typed for the previous choice must not open (or be stored for) the new one. */
    private fun cancelUnlock() {
        attempt++
        if (_state.value is SessionState.Unlocking) _state.value = SessionState.Locked
    }

    private fun select(uri: Uri) {
        database = uri
        _databaseKey.value = uri.toString()
        _databaseName.value = store.displayName(uri)
    }
}
