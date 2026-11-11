package dev.oxkey.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.material3.Switch
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.oxkey_core.Cipher
import uniffi.oxkey_core.EncryptionSettings
import uniffi.oxkey_core.Kdf
import uniffi.oxkey_core.measureIterations

private val UNLOCK_TIMES_MS = listOf(300, 500, 1000, 2000)
private val MEMORIES_MIB = listOf(32, 64, 128, 256)

/**
 * Cipher, memory and unlock time of the open database. The unlock time is a target: the phone times
 * itself and picks the Argon2 iterations, so the value is right for this device, not for the Mac.
 * Applying rewrites the file at once.
 */
@Composable
fun EncryptionScreen(session: VaultSession, onBack: () -> Unit) {
    val current = remember { session.encryptionSettings() }
    val upgradeNeeded = remember { session.needsFormatUpgrade() }
    val canEdit by session.canEdit.collectAsState()
    var saveOnly by remember { mutableStateOf(session.saveOnly()) }
    val scope = rememberCoroutineScope()
    var working by remember { mutableStateOf(false) }
    BackHandler(enabled = !working, onBack = onBack)

    var cipher by remember { mutableStateOf(if (current?.cipher == Cipher.CHA_CHA20) Cipher.CHA_CHA20 else Cipher.AES256) }
    var memory by remember { mutableStateOf(current?.memoryMib?.toInt()?.takeIf { it in MEMORIES_MIB } ?: 64) }
    var unlockMs by remember { mutableStateOf(1000) }
    var iterations by remember { mutableStateOf<ULong?>(null) } // null while measuring
    var error by remember { mutableStateOf<String?>(null) }
    val lanes = current?.parallelism?.takeIf { it > 0u } ?: 4u

    LaunchedEffect(memory, unlockMs) {
        iterations = null
        iterations = withContext(Dispatchers.Default) { measureIterations(memory.toUInt(), lanes, unlockMs.toUInt()) }
    }

    // memory x iterations is the cost of one guess; less than now means an easier target
    val weaker = current != null && current.kdf != Kdf.AES && iterations?.let {
        it.toDouble() * memory < current.iterations.toDouble() * current.memoryMib.toDouble()
    } == true
    val canApply = iterations != null && !working && !upgradeNeeded && current != null

    Column(Modifier.fillMaxSize().systemBarsPadding().padding(horizontal = 16.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onBack, enabled = !working) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back", tint = Palette.onSurface)
            }
            Text("Database", style = MaterialTheme.typography.titleMedium, color = Palette.onSurface, modifier = Modifier.weight(1f))
            TextButton(
                enabled = canApply,
                modifier = Modifier.testTag("encryption-apply"),
                onClick = {
                    val n = iterations ?: return@TextButton
                    working = true
                    error = null
                    scope.launch {
                        val failure = session.changeEncryption(
                            EncryptionSettings(cipher, Kdf.ARGON2ID, n, memory.toUInt(), lanes),
                        )
                        working = false
                        if (failure == null) onBack() else error = failure
                    }
                },
            ) { Text(if (working) "Saving…" else "Apply", color = if (canApply) Palette.accent else Palette.onSurfaceMuted) }
        }
        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 4.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Section("Autofill")
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Save only", style = MaterialTheme.typography.bodyLarge, color = Palette.onSurface, modifier = Modifier.weight(1f))
                Switch(
                    checked = saveOnly,
                    enabled = canEdit && !working,
                    onCheckedChange = { saveOnly = it; session.setSaveOnly(it) },
                    modifier = Modifier.testTag("save-only"),
                )
            }
            Text(
                "Autofill and the browser never get logins from this database; saving new logins, search and copy still work. " +
                    "Meant for a customer's database. It takes effect at once.",
                style = MaterialTheme.typography.bodySmall,
                color = Palette.onSurfaceMuted,
            )
            Section("Encryption")
            Text(
                "A longer unlock time and more memory make guessing your password slower for someone who has the file. " +
                    "The time is measured on this phone.",
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.onSurfaceMuted,
                modifier = Modifier.padding(top = 8.dp, bottom = 4.dp),
            )
            if (current != null) {
                Text(summary(current), style = MaterialTheme.typography.bodySmall, color = Palette.onSurfaceMuted, modifier = Modifier.testTag("encryption-current"))
            }
            if (upgradeNeeded) {
                Note("This database is still KDBX 3.1. Save it once from the Mac app (upgrade to KDBX 4) to change this.")
            }
            Section("Unlock time")
            Choices(UNLOCK_TIMES_MS, unlockMs, "unlock", ::seconds, !working) { unlockMs = it }
            Section("Memory")
            Choices(MEMORIES_MIB, memory, "memory", { "$it MiB" }, !working) { memory = it }
            Section("Cipher")
            Choices(listOf(Cipher.AES256, Cipher.CHA_CHA20), cipher, "cipher", { if (it == Cipher.AES256) "AES-256" else "ChaCha20" }, !working) { cipher = it }
            Text(
                if (iterations == null) "Timing this phone…" else "Argon2id · $memory MiB · $lanes lanes · $iterations iterations",
                style = MaterialTheme.typography.bodySmall,
                color = Palette.onSurfaceMuted,
                modifier = Modifier.padding(top = 20.dp).testTag("encryption-result"),
            )
            if (weaker) Note("Weaker than now: guessing the password gets cheaper for someone who has the file.")
            error?.let { Note(it, isError = true) }
        }
    }
}

@Composable
private fun Section(text: String) {
    Text(
        text.uppercase(),
        style = MaterialTheme.typography.labelSmall,
        color = Palette.onSurfaceMuted,
        modifier = Modifier.padding(top = 20.dp, bottom = 6.dp),
    )
}

@Composable
private fun Note(text: String, isError: Boolean = false) {
    Text(
        text,
        style = MaterialTheme.typography.bodySmall,
        color = if (isError) MaterialTheme.colorScheme.error else Palette.accent,
        modifier = Modifier.padding(top = 8.dp),
    )
}

/** A row of exclusive choices: tinted tiles like the editor's fields, the chosen one outlined in orange. */
@Composable
private fun <T> Choices(options: List<T>, selected: T, tag: String, label: (T) -> String, enabled: Boolean, onSelect: (T) -> Unit) {
    val shape = RoundedCornerShape(12.dp)
    Row(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        options.forEach { option ->
            val on = option == selected
            Text(
                label(option),
                style = MaterialTheme.typography.labelLarge,
                color = if (on) Palette.accent else Palette.onSurface,
                textAlign = TextAlign.Center,
                modifier = Modifier
                    .weight(1f)
                    .testTag("$tag-${label(option)}")
                    .heightIn(min = 48.dp)
                    .background(if (on) Palette.fieldFocused else Palette.field, shape)
                    .border(1.dp, if (on) Palette.accent.copy(alpha = 0.55f) else Palette.hairline, shape)
                    .selectable(selected = on, enabled = enabled, role = Role.RadioButton) { onSelect(option) }
                    .padding(horizontal = 4.dp, vertical = 14.dp),
            )
        }
    }
}

private fun seconds(ms: Int): String = if (ms % 1000 == 0) "${ms / 1000} s" else "${ms / 100 / 10.0} s"

private fun summary(s: EncryptionSettings): String {
    val cipher = when (s.cipher) {
        Cipher.AES256 -> "AES-256"
        Cipher.CHA_CHA20 -> "ChaCha20"
        else -> "Twofish"
    }
    return when (s.kdf) {
        Kdf.AES -> "Now: $cipher · AES-KDF · ${s.iterations} rounds"
        else -> "Now: $cipher · ${if (s.kdf == Kdf.ARGON2ID) "Argon2id" else "Argon2d"} · ${s.memoryMib} MiB · ${s.parallelism} lanes · ${s.iterations} iterations"
    }
}
