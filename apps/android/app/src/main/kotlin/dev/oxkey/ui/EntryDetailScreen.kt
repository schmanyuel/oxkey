package dev.oxkey.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import dev.oxkey.session.ClipboardCleaner
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.theme.Palette
import kotlinx.coroutines.delay
import uniffi.oxkey_core.CustomField
import uniffi.oxkey_core.TotpCode
import uniffi.oxkey_core.isTotpField
import uniffi.oxkey_core.totp

/** One entry: its fields with reveal and copy, and the current TOTP code with a countdown. */
@Composable
fun EntryDetailScreen(
    session: VaultSession,
    entryId: String,
    cleaner: ClipboardCleaner,
    onBack: () -> Unit,
    onEdit: () -> Unit = {},
    onHistory: () -> Unit = {},
    onDeleted: () -> Unit = onBack,
) {
    val canEdit by session.canEdit.collectAsState()
    var confirmDelete by remember { mutableStateOf(false) }
    BackHandler(onBack = onBack)
    val detail = remember(entryId) { session.entry(entryId) }
    val versions = remember(entryId) { session.history(entryId).size }
    Column(Modifier.fillMaxSize().systemBarsPadding().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back", tint = Palette.onSurface)
            }
            if (canEdit) {
                Spacer(Modifier.weight(1f))
                IconButton(onClick = onEdit) {
                    Icon(Icons.Filled.Edit, contentDescription = "Edit", tint = Palette.onSurface)
                }
                IconButton(onClick = { confirmDelete = true }) {
                    Icon(Icons.Filled.Delete, contentDescription = "Delete", tint = Palette.onSurface)
                }
            }
        }
        if (confirmDelete) {
            val permanent = session.deletesPermanently(entryId)
            AlertDialog(
                onDismissRequest = { confirmDelete = false },
                title = { Text(if (permanent) "Delete permanently?" else "Move to the recycle bin?") },
                text = { if (permanent) Text("This cannot be undone.") },
                confirmButton = {
                    TextButton(onClick = {
                        confirmDelete = false
                        session.deleteEntry(entryId)
                        onDeleted()
                    }) { Text(if (permanent) "Delete" else "Move") }
                },
                dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text("Cancel") } },
            )
        }
        if (detail == null) {
            Text("The item no longer exists.", color = Palette.onSurfaceMuted, modifier = Modifier.padding(16.dp))
            return@Column
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp), modifier = Modifier.padding(start = 4.dp)) {
            EntryIconView(detail.icon, detail.title, session, 48.dp, Modifier.sharedEntry("icon-$entryId"))
            Text(detail.title.ifBlank { "Untitled" }, modifier = Modifier.sharedEntry("title-$entryId", bounds = true), style = MaterialTheme.typography.headlineLarge, color = Palette.onSurface)
        }
        Spacer(Modifier.height(20.dp))

        val customFields = detail.customFields.filterNot { isTotpField(it.key) }
        val totpFields = detail.customFields.filter { isTotpField(it.key) }
        val rows = buildList<@Composable () -> Unit> {
            if (detail.username.isNotEmpty()) add { FieldRow("Username", detail.username, secret = false, cleaner) }
            if (detail.password.isNotEmpty()) add { FieldRow("Password", detail.password, secret = true, cleaner) }
            if (totpFields.isNotEmpty()) add { TotpRow(totpFields, cleaner) }
            if (detail.url.isNotEmpty()) add { FieldRow("URL", detail.url, secret = false, cleaner) }
            customFields.forEach { add { FieldRow(it.key, it.value, secret = it.protected, cleaner) } }
            if (detail.notes.isNotEmpty()) add { FieldRow("Notes", detail.notes, secret = false, cleaner) }
        }
        Column(Modifier.fillMaxWidth().background(Palette.card, RoundedCornerShape(16.dp)).padding(vertical = 4.dp)) {
            rows.forEachIndexed { i, row ->
                if (i > 0) HorizontalDivider(Modifier.padding(horizontal = 16.dp), color = Palette.hairline)
                row()
            }
        }
        if (detail.attachments.isNotEmpty()) {
            Spacer(Modifier.height(24.dp))
            Text("Attachments", style = MaterialTheme.typography.labelMedium, color = Palette.onSurfaceMuted, modifier = Modifier.padding(start = 4.dp, bottom = 8.dp))
            Column(Modifier.fillMaxWidth().background(Palette.card, RoundedCornerShape(16.dp)).padding(vertical = 4.dp)) {
                detail.attachments.forEachIndexed { i, a ->
                    if (i > 0) HorizontalDivider(Modifier.padding(horizontal = 16.dp), color = Palette.hairline)
                    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(a.name, style = MaterialTheme.typography.bodyLarge, color = Palette.onSurface, modifier = Modifier.weight(1f))
                        Text(readableSize(a.size), style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted)
                    }
                }
            }
        }
        if (versions > 0) {
            Spacer(Modifier.height(24.dp))
            TextButton(onClick = onHistory) { Text("History ($versions)", color = Palette.accent) }
        }
        Spacer(Modifier.height(24.dp))
    }
}

@Composable
internal fun FieldRow(label: String, value: String, secret: Boolean, cleaner: ClipboardCleaner) {
    var revealed by remember { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.labelMedium, color = Palette.onSurfaceMuted)
            Text(
                if (secret && !revealed) "••••••••" else value,
                style = MaterialTheme.typography.bodyLarge,
                color = Palette.onSurface,
            )
        }
        if (secret) {
            IconButton(onClick = { revealed = !revealed }) {
                Icon(
                    if (revealed) Icons.Filled.VisibilityOff else Icons.Filled.Visibility,
                    contentDescription = (if (revealed) "Hide " else "Reveal ") + label.lowercase(),
                    tint = Palette.onSurfaceMuted,
                )
            }
        }
        IconButton(onClick = { cleaner.copySensitive(label, value) }) {
            Icon(Icons.Filled.ContentCopy, contentDescription = "Copy " + label.lowercase(), tint = Palette.onSurfaceMuted)
        }
    }
}

@Composable
private fun TotpRow(fields: List<CustomField>, cleaner: ClipboardCleaner) {
    val code by produceState<TotpCode?>(null, fields) {
        while (true) {
            value = runCatching { totp(fields, (System.currentTimeMillis() / 1000).toULong()) }.getOrNull()
            delay(1000)
        }
    }
    val current = code ?: return
    val shown = if (current.code.length == 6) current.code.chunked(3).joinToString(" ") else current.code
    val urgent = current.remaining <= 5u
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text("One-time code", style = MaterialTheme.typography.labelMedium, color = Palette.onSurfaceMuted)
            Text(shown, style = MaterialTheme.typography.headlineLarge, color = if (urgent) Palette.groupColors(true)[6] else Palette.accent)
        }
        CircularProgressIndicator(
            progress = { current.remaining.toFloat() / current.period.toFloat() },
            modifier = Modifier.size(28.dp),
            color = if (urgent) Palette.groupColors(true)[6] else Palette.accent,
            trackColor = Color.Transparent,
            strokeWidth = 3.dp,
        )
        IconButton(onClick = { cleaner.copySensitive("One-time code", current.code) }) {
            Icon(Icons.Filled.ContentCopy, contentDescription = "Copy code", tint = Palette.onSurfaceMuted)
        }
    }
}

private fun readableSize(bytes: ULong): String = when {
    bytes < 1024uL -> "$bytes B"
    bytes < 1024uL * 1024uL -> "${bytes / 1024uL} KB"
    else -> "%.1f MB".format(bytes.toDouble() / (1024 * 1024))
}
