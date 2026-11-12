package dev.oxkey.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.CreateNewFolder
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DriveFileMove
import androidx.compose.material.icons.filled.Palette
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.filled.Security
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Layers
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.withFrameNanos
import kotlinx.coroutines.launch
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.theme.Palette
import uniffi.oxkey_core.EntryIcon
import uniffi.oxkey_core.EntrySummary

/**
 * Browsing an unlocked database: All Entries and the groups at the top, drilling into subgroups,
 * with a search field above. Navigation state lives here, so it is gone once the vault locks.
 */
@Composable
fun BrowseScreen(
    session: VaultSession,
    unlocked: SessionState.Unlocked,
    onOpenEntry: (String) -> Unit,
    onNewEntry: (groupId: String) -> Unit = {},
    onAllowEditing: () -> Unit = {},
    onEncryption: () -> Unit = {},
    nav: BrowseNav = remember { BrowseNav() },
) {
    val canEdit by session.canEdit.collectAsState()
    val saveError by session.saveError.collectAsState()
    var stack by nav::stack
    var query by nav::query
    val searching = query.isNotBlank()
    val results = remember(query) { if (query.isBlank()) emptyList() else session.search(query) }
    BackHandler(enabled = stack.isNotEmpty() && !searching) { stack = stack.dropLast(1) }

    val root = unlocked.root
    val groupNames = remember(root) { groupNamesByEntry(root) }
    val current = stack.lastOrNull()
    val currentGroup = (current as? Destination.Group)?.let { findGroup(root, it.id) }
    // what the group dialogs are about: a new group under a parent, a rename, or a delete
    var dialog by remember { mutableStateOf<GroupDialog?>(null) }
    val manageable = canEdit && currentGroup != null && currentGroup.id != unlocked.recycleBinId

    Box(Modifier.fillMaxSize()) {
    Column(Modifier.fillMaxSize().systemBarsPadding().padding(horizontal = 16.dp)) {
        Spacer(Modifier.height(12.dp))
        if (current != null && !searching) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = { stack = stack.dropLast(1) }) {
                    Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back", tint = Palette.onSurface)
                }
                Text(
                    if (current is Destination.AllEntries) "All Entries" else currentGroup?.name.orEmpty(),
                    style = MaterialTheme.typography.titleMedium,
                    color = Palette.onSurface,
                    modifier = Modifier.weight(1f),
                )
                if (canEdit && currentGroup != null) {
                    IconButton(onClick = { dialog = GroupDialog.Create(currentGroup.id) }) {
                        Icon(Icons.Filled.CreateNewFolder, contentDescription = "New group", tint = Palette.onSurfaceMuted)
                    }
                }
                if (manageable) {
                    IconButton(onClick = { dialog = GroupDialog.Icon(currentGroup!!.id, currentGroup.icon) }, modifier = Modifier.testTag("group-icon")) {
                        Icon(Icons.Filled.Palette, contentDescription = "Change icon", tint = Palette.onSurfaceMuted)
                    }
                    IconButton(onClick = { dialog = GroupDialog.Rename(currentGroup!!.id, currentGroup.name) }) {
                        Icon(Icons.Filled.Edit, contentDescription = "Rename group", tint = Palette.onSurfaceMuted)
                    }
                    IconButton(onClick = { dialog = GroupDialog.Move(currentGroup!!.id) }, modifier = Modifier.testTag("move-group")) {
                        Icon(Icons.Filled.DriveFileMove, contentDescription = "Move group", tint = Palette.onSurfaceMuted)
                    }
                    IconButton(onClick = { dialog = GroupDialog.Delete(currentGroup!!.id) }) {
                        Icon(Icons.Filled.Delete, contentDescription = "Delete group", tint = Palette.onSurfaceMuted)
                    }
                }
            }
        } else {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(root.name, style = MaterialTheme.typography.titleLarge, color = Palette.onSurface, modifier = Modifier.weight(1f).padding(start = 4.dp))
                if (canEdit && !searching) {
                    IconButton(onClick = onEncryption, modifier = Modifier.testTag("open-encryption")) {
                        Icon(Icons.Filled.Security, contentDescription = "Encryption", tint = Palette.onSurfaceMuted)
                    }
                    IconButton(onClick = { dialog = GroupDialog.Create(root.id) }) {
                        Icon(Icons.Filled.CreateNewFolder, contentDescription = "New group", tint = Palette.onSurfaceMuted)
                    }
                }
            }
        }
        // the field is a 48 dp touch target around a 36 dp pill, so 6 dp of its height is already air
        Spacer(Modifier.height(2.dp))
        SearchField(value = query, onValueChange = { query = it })
        Spacer(Modifier.height(2.dp))
        if (!canEdit) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("Read-only.", style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted, modifier = Modifier.weight(1f))
                TextButton(onClick = onAllowEditing) { Text("Choose the file again to edit", color = Palette.accent) }
            }
        }
        saveError?.let {
            Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(vertical = 4.dp))
        }

        // each level of the group tree slides in from the side; search and the tree cross-fade
        AnimatedContent(
            targetState = ListKey(searching, current, if (searching) 0 else stack.size),
            transitionSpec = {
                when {
                    targetState.depth == initialState.depth -> fadeIn(tween(180)).togetherWith(fadeOut(tween(120)))
                    else -> Motion.step(forward = targetState.depth > initialState.depth)
                }.apply { targetContentZIndex = targetState.depth.toFloat() }
            },
            label = "browse",
        ) { key ->
            val dest = key.dest
            val group = (dest as? Destination.Group)?.let { findGroup(root, it.id) }
            LazyColumn(Modifier.fillMaxSize()) {
                when {
                    key.searching -> entryItems(results, session, onOpenEntry, nav, groupNames)
                    dest == null -> {
                        item {
                            NavRow(Icons.Filled.Layers, Palette.accent, "All Entries", allEntries(root, unlocked.recycleBinId).size) {
                                stack = listOf(Destination.AllEntries)
                            }
                        }
                        items(topLevelGroups(root, unlocked.recycleBinId)) { row ->
                            GroupRow(row.name, row.count, row.isRecycleBin, row.icon, session) { stack = listOf(Destination.Group(row.id)) }
                        }
                    }
                    dest is Destination.AllEntries -> entryItems(allEntries(root, unlocked.recycleBinId), session, onOpenEntry, nav, groupNames)
                    group != null -> {
                        items(group.children) { child ->
                            GroupRow(child.name, entryCount(child), false, child.icon, session) { stack = stack + Destination.Group(child.id) }
                        }
                        entryItems(group.entries, session, onOpenEntry, nav)
                    }
                }
            }
        }
    }
    dialog?.let { d ->
        GroupDialogs(
            session, d, unlocked,
            onClose = { dialog = null },
            onDeleted = { stack = stack.dropLast(1) },
            // the group has a new place in the tree: show it there, so Back leads to its new parent
            onMoved = { path -> stack = path.map { Destination.Group(it) } },
        )
    }
    if (canEdit) {
        FloatingActionButton(
            onClick = { onNewEntry(currentGroup?.id ?: root.id) },
            modifier = Modifier.align(Alignment.BottomEnd).systemBarsPadding().padding(16.dp),
            containerColor = Palette.accent,
            contentColor = Palette.horizonBase,
        ) { Icon(Icons.Filled.Add, contentDescription = "New entry") }
    }
    }
}

private data class ListKey(val searching: Boolean, val dest: Destination?, val depth: Int)

private sealed interface GroupDialog {
    data class Create(val parentId: String) : GroupDialog
    data class Rename(val id: String, val name: String) : GroupDialog
    data class Delete(val id: String) : GroupDialog
    data class Move(val id: String) : GroupDialog
    data class Icon(val id: String, val current: EntryIcon) : GroupDialog
}

@Composable
private fun GroupDialogs(
    session: VaultSession,
    dialog: GroupDialog,
    unlocked: SessionState.Unlocked,
    onClose: () -> Unit,
    onDeleted: () -> Unit,
    onMoved: (path: List<String>) -> Unit,
) {
    when (dialog) {
        is GroupDialog.Icon -> BuiltinIconDialog(
            current = dialog.current,
            onPick = { index -> session.setGroupIcon(dialog.id, index); onClose() },
            onDismiss = onClose,
        )
        is GroupDialog.Move -> {
            val targets = remember(unlocked.root, dialog.id) { moveTargets(unlocked.root, dialog.id, unlocked.recycleBinId) }
            AlertDialog(
                onDismissRequest = onClose,
                title = { Text("Move group to") },
                text = {
                    if (targets.isEmpty()) {
                        Text("There is no other place for this group.")
                    } else {
                        Column(Modifier.verticalScroll(rememberScrollState())) {
                            targets.forEach { t ->
                                Text(
                                    t.name,
                                    style = MaterialTheme.typography.bodyLarge,
                                    color = Palette.onSurface,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("move-target")
                                        .clickable {
                                            session.moveGroup(dialog.id, t.id)
                                            // the target is not inside the moved group, so its path in the old tree still holds
                                            onMoved((groupPath(unlocked.root, t.id) ?: emptyList()) + dialog.id)
                                            onClose()
                                        }
                                        .padding(start = (16 * t.depth).dp, top = 12.dp, bottom = 12.dp),
                                )
                            }
                        }
                    }
                },
                confirmButton = {},
                dismissButton = { TextButton(onClick = onClose) { Text("Cancel") } },
            )
        }
        is GroupDialog.Delete -> {
            val permanent = session.deletesPermanently(dialog.id)
            AlertDialog(
                onDismissRequest = onClose,
                title = { Text(if (permanent) "Delete permanently?" else "Move to the recycle bin?") },
                text = { Text(if (permanent) "The group and everything in it will be gone. This cannot be undone." else "The group moves with everything in it.") },
                confirmButton = {
                    TextButton(onClick = {
                        session.deleteGroup(dialog.id)
                        onClose()
                        onDeleted()
                    }) { Text(if (permanent) "Delete" else "Move") }
                },
                dismissButton = { TextButton(onClick = onClose) { Text("Cancel") } },
            )
        }
        else -> {
            val initial = (dialog as? GroupDialog.Rename)?.name.orEmpty()
            var name by remember { mutableStateOf(initial) }
            val creating = dialog is GroupDialog.Create
            AlertDialog(
                onDismissRequest = onClose,
                title = { Text(if (creating) "New group" else "Rename group") },
                text = {
                    OutlinedTextField(
                        value = name, onValueChange = { name = it }, singleLine = true,
                        modifier = Modifier.fillMaxWidth().testTag("group-name"), label = { Text("Name") },
                    )
                },
                confirmButton = {
                    TextButton(enabled = name.isNotBlank(), onClick = {
                        when (dialog) {
                            is GroupDialog.Create -> session.createGroup(dialog.parentId, name.trim())
                            is GroupDialog.Rename -> session.renameGroup(dialog.id, name.trim())
                            else -> Unit
                        }
                        onClose()
                    }) { Text(if (creating) "Create" else "Save") }
                },
                dismissButton = { TextButton(onClick = onClose) { Text("Cancel") } },
            )
        }
    }
}

private fun androidx.compose.foundation.lazy.LazyListScope.entryItems(
    entries: List<EntrySummary>,
    session: VaultSession,
    onOpenEntry: (String) -> Unit,
    nav: BrowseNav,
    groupNames: Map<String, String> = emptyMap(),
) {
    // no keys: a database may hold two entries with the same UUID, and LazyColumn throws on that
    itemsIndexed(entries) { index, entry ->
        val shared = nav.tapped == entry.id to index
        val scope = rememberCoroutineScope()
        Column {
        Row(
            Modifier
                .fillMaxWidth()
                .testTag("entry-row")
                // the row takes on its shared-element role the moment a finger lands, a few frames before
                // the click, so the transition already knows where the icon and title start
                .pointerInput(entry.id, index) {
                    awaitEachGesture {
                        awaitFirstDown(requireUnconsumed = false)
                        nav.tapped = entry.id to index
                    }
                }
                .clickable {
                    // a quick tap lands down and up in one frame: wait one more so the row has its role
                    nav.tapped = entry.id to index
                    scope.launch {
                        withFrameNanos { }
                        onOpenEntry(entry.id)
                    }
                }
                .padding(horizontal = 4.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            EntryIconView(entry.icon, entry.title, session, 40.dp, Modifier.sharedEntry("icon-${entry.id}", shared))
            Column(Modifier.weight(1f)) {
                Text(entry.title.ifBlank { "Untitled" }, modifier = Modifier.sharedEntry("title-${entry.id}", shared, bounds = true), style = MaterialTheme.typography.titleMedium, color = Palette.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val subtitle = listOf(entry.username, groupNames[entry.id].orEmpty()).filter { it.isNotBlank() }.joinToString(" · ")
                if (subtitle.isNotEmpty()) {
                    Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        HorizontalDivider(Modifier.padding(start = 58.dp), color = Palette.hairline)
        }
    }
}

@Composable
private fun GroupRow(name: String, count: Int?, isRecycleBin: Boolean, icon: EntryIcon, session: VaultSession, onClick: () -> Unit) {
    if (isRecycleBin) {
        NavRow(Icons.Filled.Delete, Palette.onSurfaceMuted, name, null, onClick)
        return
    }
    val tint = Palette.groupColors(dark = true)[groupColorIndex(name)]
    when {
        // as on the Mac: the default folder keeps the symbol guessed from the name, a chosen icon wins
        isDefaultFolder(icon) -> NavRow(groupSymbol(name).icon, tint, name, count, onClick)
        icon is EntryIcon.Builtin -> NavRow(builtinIcon(icon.index), tint, name, count, onClick)
        else -> NavRow(name, count, onClick) { EntryIconView(icon, name, session, 22.dp) }
    }
}

@Composable
private fun NavRow(icon: ImageVector, tint: Color, title: String, count: Int?, onClick: () -> Unit) =
    NavRow(title, count, onClick) { Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(22.dp)) }

@Composable
private fun NavRow(title: String, count: Int?, onClick: () -> Unit, leading: @Composable () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 4.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        leading()
        Text(title, style = MaterialTheme.typography.titleMedium, color = Palette.onSurface, modifier = Modifier.weight(1f))
        if (count != null) {
            Text(count.toString(), style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted)
        }
    }
}
