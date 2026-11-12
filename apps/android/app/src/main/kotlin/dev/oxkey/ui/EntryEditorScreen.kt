package dev.oxkey.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.AutoFixHigh
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.LockOpen
import androidx.compose.material.icons.filled.RemoveCircleOutline
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import dev.oxkey.session.VaultSession
import dev.oxkey.session.message
import dev.oxkey.ui.theme.Palette
import uniffi.oxkey_core.CustomField
import uniffi.oxkey_core.EntryDraft
import uniffi.oxkey_core.isExtraUrlKey

/**
 * Edits an entry ([entryId]) or creates one in [groupId] ([entryId] null), custom fields included.
 * Tags, attachments and history are left as they are. [onDone] gets the saved entry's id, or null when
 * the user left without saving.
 */
@Composable
fun EntryEditorScreen(session: VaultSession, groupId: String, entryId: String?, onDone: (String?) -> Unit) {
    BackHandler { onDone(null) }
    val existing = remember(entryId) { entryId?.let(session::entry) }
    var title by remember { mutableStateOf(existing?.title.orEmpty()) }
    var username by remember { mutableStateOf(existing?.username.orEmpty()) }
    var password by remember { mutableStateOf(existing?.password.orEmpty()) }
    var url by remember { mutableStateOf(existing?.url.orEmpty()) }
    var notes by remember { mutableStateOf(existing?.notes.orEmpty()) }
    var revealed by remember { mutableStateOf(false) }
    var generating by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    // the core also lists the additional-URL fields as custom fields; here they are edited as addresses
    val fields = remember(entryId) { mutableStateListOf<CustomField>().apply { existing?.customFields?.filterNot { isExtraUrlKey(it.key) }?.let(::addAll) } }
    val extras = remember(entryId) { mutableStateListOf<String>().apply { existing?.extraUrls?.let(::addAll) } }
    var pickingApp by remember { mutableStateOf(false) }

    fun save() {
        try {
            val draft = EntryDraft(
                id = entryId, title = title, username = username, password = password, url = url, notes = notes,
                customFields = fields.filter { it.key.isNotBlank() || it.value.isNotEmpty() }, tags = null,
                extraUrls = extras.map { it.trim() }.filter { it.isNotEmpty() },
            )
            onDone(session.saveEntry(groupId, draft))
        } catch (e: Exception) {
            error = message(e)
        }
    }

    Column(Modifier.fillMaxSize().systemBarsPadding().imePadding().padding(horizontal = 16.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { onDone(null) }) {
                Icon(Icons.Filled.Close, contentDescription = "Cancel", tint = Palette.onSurface)
            }
            Text(
                if (entryId == null) "New entry" else "Edit entry",
                style = MaterialTheme.typography.titleMedium,
                color = Palette.onSurface,
                modifier = Modifier.weight(1f),
            )
            TextButton(onClick = ::save) { Text("Save", color = Palette.accent) }
        }
        // the header stays put so Save is reachable however many fields are added
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(0.dp)) {
            Field("Title", title, "title") { title = it }
            Field("Username", username, "username") { username = it }
            Field(
                "Password", password, "password",
                visual = if (revealed) VisualTransformation.None else PasswordVisualTransformation(),
                trailing = {
                    Row {
                        IconButton(onClick = { generating = true }) {
                            Icon(Icons.Filled.AutoFixHigh, contentDescription = "Generate password", tint = Palette.accent)
                        }
                        IconButton(onClick = { revealed = !revealed }) {
                            Icon(
                                if (revealed) Icons.Filled.VisibilityOff else Icons.Filled.Visibility,
                                contentDescription = if (revealed) "Hide password" else "Reveal password",
                                tint = Palette.onSurfaceMuted,
                            )
                        }
                    }
                },
            ) { password = it }
            Field("URL", url, "url", keyboardType = KeyboardType.Uri) { url = it }
            extras.forEachIndexed { i, u ->
                if (appPackage(u) != null) {
                    ExtraAppRow(u, onRemove = { extras.removeAt(i) })
                } else {
                    Field(
                        "Website", u, "extra-url-$i", keyboardType = KeyboardType.Uri,
                        trailing = {
                            IconButton(onClick = { extras.removeAt(i) }) {
                                Icon(Icons.Filled.RemoveCircleOutline, contentDescription = "Remove address", tint = Palette.onSurfaceMuted)
                            }
                        },
                    ) { extras[i] = it }
                }
            }
            Row {
                TextButton(onClick = { extras.add("") }) {
                    Icon(Icons.Filled.Add, contentDescription = null, tint = Palette.accent)
                    Spacer(Modifier.width(6.dp))
                    Text("Add website", color = Palette.accent)
                }
                TextButton(onClick = { pickingApp = true }) {
                    Icon(Icons.Filled.Add, contentDescription = null, tint = Palette.accent)
                    Spacer(Modifier.width(6.dp))
                    Text("Add app", color = Palette.accent)
                }
            }
            Field("Notes", notes, "notes", singleLine = false) { notes = it }
            if (fields.isNotEmpty()) {
                Text(
                    "CUSTOM FIELDS",
                    style = MaterialTheme.typography.labelSmall,
                    color = Palette.onSurfaceMuted,
                    modifier = Modifier.padding(start = 4.dp, top = 24.dp, bottom = 4.dp),
                )
            }
            fields.forEachIndexed { i, f ->
                CustomFieldRow(
                    f, i,
                    onChange = { fields[i] = it },
                    onRemove = { fields.removeAt(i) },
                )
            }
            TextButton(onClick = { fields.add(CustomField("", "", false)) }) {
                Icon(Icons.Filled.Add, contentDescription = null, tint = Palette.accent)
                Spacer(Modifier.width(6.dp))
                Text("Add field", color = Palette.accent)
            }
            error?.let {
                Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.testTag("error"))
            }
            Spacer(Modifier.height(12.dp))
        }
        if (pickingApp) {
            AppPickerDialog(
                onPick = { pkg -> (APP_PREFIX + pkg).let { if (it !in extras) extras.add(it) }; pickingApp = false },
                onDismiss = { pickingApp = false },
            )
        }
        if (generating) {
            PasswordGeneratorDialog(
                onUse = { password = it; revealed = true; generating = false },
                onDismiss = { generating = false },
            )
        }
    }
}

/** An app among the entry's addresses: its name (or the package when it is not installed) with a remove button. */
@Composable
private fun ExtraAppRow(url: String, onRemove: () -> Unit) {
    val pkg = appPackage(url).orEmpty()
    val label = appLabel(LocalContext.current.packageManager, pkg)
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 64.dp)
            .drawBehind { drawLine(Palette.hairline, Offset(0f, size.height - 0.5f), Offset(size.width, size.height - 0.5f), 1f) }
            .padding(start = 4.dp, top = 10.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text("App", style = MaterialTheme.typography.labelMedium, color = Palette.onSurfaceMuted)
            Text(label ?: pkg, style = MaterialTheme.typography.bodyLarge, color = Palette.onSurface)
            if (label != null) Text(pkg, style = MaterialTheme.typography.labelSmall, color = Palette.onSurfaceMuted)
        }
        IconButton(onClick = onRemove) {
            Icon(Icons.Filled.RemoveCircleOutline, contentDescription = "Remove address", tint = Palette.onSurfaceMuted)
        }
    }
}

/** Name and value of one custom field, with a switch for hiding the value and a remove button. */
@Composable
private fun CustomFieldRow(field: CustomField, index: Int, onChange: (CustomField) -> Unit, onRemove: () -> Unit) {
    Column {
        Field("Field name", field.key, "field-name-$index", trailing = {
            Row {
                IconButton(onClick = { onChange(field.copy(protected = !field.protected)) }) {
                    Icon(
                        if (field.protected) Icons.Filled.Lock else Icons.Filled.LockOpen,
                        contentDescription = if (field.protected) "Unprotect field" else "Protect field",
                        tint = if (field.protected) Palette.accent else Palette.onSurfaceMuted,
                    )
                }
                IconButton(onClick = onRemove) {
                    Icon(Icons.Filled.RemoveCircleOutline, contentDescription = "Remove field", tint = Palette.onSurfaceMuted)
                }
            }
        }) { onChange(field.copy(key = it)) }
        Field(
            "Field value", field.value, "field-value-$index",
            singleLine = !field.value.contains('\n'),
            visual = if (field.protected) PasswordVisualTransformation() else VisualTransformation.None,
        ) { onChange(field.copy(value = it)) }
    }
}

/**
 * One editor row, flat like the search field: a small label above the value, a hairline below that turns
 * into an orange 2 dp line while the row has focus. `BasicTextField`, because Material's fields are
 * outlined boxes. The tag sits on the editable node.
 */
@Composable
private fun Field(
    label: String,
    value: String,
    tag: String,
    singleLine: Boolean = true,
    keyboardType: KeyboardType = KeyboardType.Text,
    visual: VisualTransformation = VisualTransformation.None,
    trailing: @Composable (() -> Unit)? = null,
    onChange: (String) -> Unit,
) {
    var focused by remember { mutableStateOf(false) }
    val line = if (focused) Palette.accent else Palette.hairline
    val lineWidth = if (focused) 2.dp else 1.dp
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 64.dp)
            .drawBehind {
                val w = lineWidth.toPx()
                drawLine(line, Offset(0f, size.height - w / 2), Offset(size.width, size.height - w / 2), w)
            }
            .padding(start = 4.dp, top = 10.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                label,
                style = MaterialTheme.typography.labelMedium,
                color = if (focused) Palette.accent else Palette.onSurfaceMuted,
                modifier = Modifier.clearAndSetSemantics {},
            )
            BasicTextField(
                value = value,
                onValueChange = onChange,
                singleLine = singleLine,
                minLines = if (singleLine) 1 else 3,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = Palette.onSurface),
                cursorBrush = SolidColor(Palette.accent),
                visualTransformation = visual,
                keyboardOptions = KeyboardOptions(keyboardType = keyboardType),
                modifier = Modifier
                    .fillMaxWidth()
                    .testTag(tag)
                    .onFocusChanged { focused = it.isFocused }
                    .semantics { contentDescription = label },
            )
        }
        trailing?.invoke()
    }
}
