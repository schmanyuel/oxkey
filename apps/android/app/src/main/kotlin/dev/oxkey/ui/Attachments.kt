package dev.oxkey.ui

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.SaveAlt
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.theme.Palette
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import uniffi.oxkey_core.AttachmentInfo

/** The largest file that can be attached on the phone; it is held in memory while it is encrypted. */
internal const val MAX_ATTACHMENT_BYTES = 32 * 1024 * 1024

/** All of [input], or null when it is longer than [max] bytes (nothing more is read then). */
internal fun readLimited(input: InputStream, max: Int): ByteArray? {
    val out = ByteArrayOutputStream()
    val buffer = ByteArray(64 * 1024)
    while (true) {
        val n = input.read(buffer)
        if (n < 0) break
        if (out.size() + n > max) return null
        out.write(buffer, 0, n)
    }
    return out.toByteArray()
}

private fun displayName(resolver: ContentResolver, uri: Uri): String? = try {
    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0)?.trim()?.takeIf(String::isNotEmpty) else null
    }
} catch (e: Exception) {
    null
}

/** Writes the attachment [name] of [entryId] into the file the user picked. Returns an error text, or null. */
internal fun exportAttachment(context: Context, session: VaultSession, entryId: String, name: String, uri: Uri): String? {
    val data = session.attachment(entryId, name) ?: return "Could not read $name."
    return try {
        val out = context.contentResolver.openOutputStream(uri, "wt") ?: return "Could not write the file."
        out.use { it.write(data) }
        null
    } catch (e: IOException) {
        "Could not write the file."
    } finally {
        data.fill(0)
    }
}

/** Attaches the file the user picked to [entryId]. A file of the same name is replaced. Returns an error text, or null. */
internal fun importAttachment(context: Context, session: VaultSession, entryId: String, uri: Uri): String? {
    val name = displayName(context.contentResolver, uri) ?: uri.lastPathSegment?.substringAfterLast('/')?.takeIf(String::isNotBlank) ?: "attachment"
    val data = try {
        val input = context.contentResolver.openInputStream(uri) ?: return "Could not read the file."
        input.use { readLimited(it, MAX_ATTACHMENT_BYTES) } ?: return "$name is larger than ${MAX_ATTACHMENT_BYTES / (1024 * 1024)} MB."
    } catch (e: IOException) {
        return "Could not read the file."
    }
    return try {
        session.addAttachment(entryId, name, data)
        null
    } catch (e: Exception) {
        "Could not attach $name."
    } finally {
        data.fill(0)
    }
}

/**
 * The attachments of one entry: save each into a file the user picks, and, when the database can be edited,
 * add files and remove them (a removed attachment stays in the entry's history). [onChanged] after the entry changed.
 */
@Composable
internal fun AttachmentsSection(
    session: VaultSession,
    entryId: String,
    attachments: List<AttachmentInfo>,
    canEdit: Boolean,
    onChanged: () -> Unit,
) {
    if (attachments.isEmpty() && !canEdit) return
    val context = LocalContext.current
    var note by remember { mutableStateOf<String?>(null) }
    var exporting by remember { mutableStateOf<String?>(null) }
    var removing by remember { mutableStateOf<String?>(null) }
    val export = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val name = exporting
        exporting = null
        if (uri != null && name != null) note = exportAttachment(context, session, entryId, name, uri)
    }
    val attach = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            note = importAttachment(context, session, entryId, uri)
            onChanged()
        }
    }
    Spacer(Modifier.height(24.dp))
    Text("Attachments", style = MaterialTheme.typography.labelMedium, color = Palette.onSurfaceMuted, modifier = Modifier.padding(start = 4.dp, bottom = 8.dp))
    if (attachments.isNotEmpty()) {
        Column(Modifier.fillMaxWidth().background(Palette.card, RoundedCornerShape(16.dp)).padding(vertical = 4.dp)) {
            attachments.forEachIndexed { i, a ->
                if (i > 0) HorizontalDivider(Modifier.padding(horizontal = 16.dp), color = Palette.hairline)
                Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 2.dp, bottom = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(a.name, style = MaterialTheme.typography.bodyLarge, color = Palette.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(readableSize(a.size), style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted)
                    }
                    IconButton(onClick = { exporting = a.name; export.launch(a.name) }, modifier = Modifier.testTag("attachment-save")) {
                        Icon(Icons.Filled.SaveAlt, contentDescription = "Save ${a.name}", tint = Palette.onSurfaceMuted)
                    }
                    if (canEdit) {
                        IconButton(onClick = { removing = a.name }, modifier = Modifier.testTag("attachment-remove")) {
                            Icon(Icons.Filled.Delete, contentDescription = "Remove ${a.name}", tint = Palette.onSurfaceMuted)
                        }
                    }
                }
            }
        }
    }
    if (canEdit) {
        TextButton(onClick = { attach.launch(arrayOf("*/*")) }, modifier = Modifier.testTag("add-attachment")) {
            Text("Add attachment", color = Palette.accent)
        }
    }
    note?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(start = 4.dp).testTag("attachment-note")) }
    removing?.let { name ->
        AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text("Remove $name?") },
            text = { Text("It stays in the entry's history.") },
            confirmButton = {
                TextButton(onClick = {
                    removing = null
                    note = try {
                        session.removeAttachment(entryId, name)
                        null
                    } catch (e: Exception) {
                        "Could not remove $name."
                    }
                    onChanged()
                }) { Text("Remove") }
            },
            dismissButton = { TextButton(onClick = { removing = null }) { Text("Cancel") } },
        )
    }
}
