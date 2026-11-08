package dev.oxkey.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import dev.oxkey.session.ClipboardCleaner
import dev.oxkey.session.VaultSession
import dev.oxkey.session.message
import dev.oxkey.ui.theme.Palette
import java.text.DateFormat
import java.util.Date
import uniffi.oxkey_core.HistoryVersion
import uniffi.oxkey_core.isTotpField

/**
 * The older versions of an entry, newest first, with their fields (secrets hidden until revealed)
 * and a restore button. Restoring keeps the current version in the history, so it can be undone.
 */
@Composable
fun EntryHistoryScreen(
    session: VaultSession,
    entryId: String,
    cleaner: ClipboardCleaner,
    onBack: () -> Unit,
    onRestored: () -> Unit,
) {
    BackHandler(onBack = onBack)
    val canEdit = session.canEdit.value
    val versions = remember(entryId) { session.history(entryId).reversed() }
    var restoring by remember { mutableStateOf<HistoryVersion?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    Column(Modifier.fillMaxSize().systemBarsPadding().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back", tint = Palette.onSurface)
            }
            Text("History", style = MaterialTheme.typography.titleMedium, color = Palette.onSurface)
        }
        error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(8.dp)) }
        versions.forEach { v ->
            Spacer(Modifier.height(16.dp))
            val date = v.modified?.let { DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(it * 1000)) } ?: "Unknown date"
            Row(Modifier.padding(start = 4.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(date, style = MaterialTheme.typography.labelMedium, color = Palette.onSurfaceMuted, modifier = Modifier.weight(1f))
                if (canEdit) TextButton(onClick = { restoring = v }) { Text("Restore", color = Palette.accent) }
            }
            val e = v.entry
            val rows = buildList<@Composable () -> Unit> {
                add { FieldRow("Title", e.title.ifBlank { "Untitled" }, secret = false, cleaner) }
                if (e.username.isNotEmpty()) add { FieldRow("Username", e.username, secret = false, cleaner) }
                if (e.password.isNotEmpty()) add { FieldRow("Password", e.password, secret = true, cleaner) }
                if (e.url.isNotEmpty()) add { FieldRow("URL", e.url, secret = false, cleaner) }
                e.customFields.filterNot { isTotpField(it.key) }.forEach { add { FieldRow(it.key, it.value, secret = it.protected, cleaner) } }
                if (e.notes.isNotEmpty()) add { FieldRow("Notes", e.notes, secret = false, cleaner) }
            }
            Column(Modifier.fillMaxWidth().background(Palette.card, RoundedCornerShape(16.dp)).padding(vertical = 4.dp)) {
                rows.forEachIndexed { i, row ->
                    if (i > 0) HorizontalDivider(Modifier.padding(horizontal = 16.dp), color = Palette.hairline)
                    row()
                }
            }
        }
        Spacer(Modifier.height(24.dp))
    }
    restoring?.let { v ->
        AlertDialog(
            onDismissRequest = { restoring = null },
            title = { Text("Restore this version?") },
            text = { Text("The current version stays in the history.") },
            confirmButton = {
                TextButton(onClick = {
                    restoring = null
                    try {
                        session.restoreVersion(entryId, v.index)
                        onRestored()
                    } catch (e: Exception) {
                        error = message(e)
                    }
                }) { Text("Restore version") }
            },
            dismissButton = { TextButton(onClick = { restoring = null }) { Text("Cancel") } },
        )
    }
}
