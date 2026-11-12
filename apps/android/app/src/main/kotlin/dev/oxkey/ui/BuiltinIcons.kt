package dev.oxkey.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.oxkey.ui.theme.Palette
import uniffi.oxkey_core.EntryIcon

/** The 69 KeePass built-in icons in index order, as the closest Material icons (the Mac app maps them to SF Symbols). */
internal val builtinIcons: List<ImageVector> = listOf(
    Icons.Filled.Key, Icons.Filled.Language, Icons.Filled.Warning, Icons.Filled.Dns, Icons.Filled.Bookmark, // 0-4
    Icons.Filled.Group, Icons.Filled.Extension, Icons.Filled.EditNote, Icons.Filled.Hub, Icons.Filled.Badge, // 5-9
    Icons.Filled.Description, Icons.Filled.PhotoCamera, Icons.Filled.CellTower, Icons.Filled.VpnKey, Icons.Filled.FlashOn, // 10-14
    Icons.Filled.DocumentScanner, Icons.Filled.Stars, Icons.Filled.Album, Icons.Filled.Monitor, Icons.Filled.Mail, // 15-19
    Icons.Filled.Settings, Icons.Filled.ContentPaste, Icons.Filled.NoteAdd, Icons.Filled.Tv, Icons.Filled.ElectricBolt, // 20-24
    Icons.Filled.Inbox, Icons.Filled.Storage, Icons.Filled.Usb, Icons.Filled.Help, Icons.Filled.Lock, // 25-29
    Icons.Filled.Terminal, Icons.Filled.Print, Icons.Filled.GridView, Icons.Filled.PlayArrow, Icons.Filled.Tune, // 30-34
    Icons.Filled.DesktopWindows, Icons.Filled.Archive, Icons.Filled.CreditCard, Icons.Filled.SdStorage, Icons.Filled.Schedule, // 35-39
    Icons.Filled.Drafts, Icons.Filled.Flag, Icons.Filled.Memory, Icons.Filled.Delete, Icons.Filled.StickyNote2, // 40-44
    Icons.Filled.HourglassEmpty, Icons.Filled.Info, Icons.Filled.Inventory2, Icons.Filled.Folder, Icons.Filled.FolderOpen, // 45-49
    Icons.Filled.CreateNewFolder, Icons.Filled.LockOpen, Icons.Filled.Https, Icons.Filled.CheckCircle, Icons.Filled.Edit, // 50-54
    Icons.Filled.Image, Icons.Filled.MenuBook, Icons.Filled.FormatListBulleted, Icons.Filled.HowToReg, Icons.Filled.Build, // 55-59
    Icons.Filled.Home, Icons.Filled.Star, Icons.Filled.Pets, Icons.Filled.Eco, Icons.Filled.EmojiFoodBeverage, // 60-64
    Icons.Filled.Book, Icons.Filled.AttachMoney, Icons.Filled.Verified, Icons.Filled.Smartphone, // 65-68
)

/** KeePass' default group icon (closed and open folder): such a group keeps the symbol guessed from its name. */
internal fun isDefaultFolder(icon: EntryIcon) = icon is EntryIcon.Builtin && (icon.index == 48u || icon.index == 49u)

internal fun builtinIcon(index: UInt): ImageVector = builtinIcons.getOrElse(index.toInt()) { builtinIcons[0] }

/** A grid of the built-in icons; [onPick] gets the index of the tapped one. The current icon is highlighted. */
@Composable
internal fun BuiltinIconDialog(current: EntryIcon, onPick: (UInt) -> Unit, onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Choose an icon") },
        text = {
            LazyVerticalGrid(
                GridCells.Adaptive(48.dp),
                Modifier.testTag("icon-grid"),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                itemsIndexed(builtinIcons) { index, icon ->
                    val selected = (current as? EntryIcon.Builtin)?.index == index.toUInt()
                    Box(
                        Modifier
                            .size(48.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(if (selected) Palette.accent.copy(alpha = 0.22f) else Palette.field)
                            .clickable { onPick(index.toUInt()) }
                            .semantics { contentDescription = "Icon ${index + 1}" },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(icon, contentDescription = null, tint = if (selected) Palette.accent else Palette.onSurface)
                    }
                }
            }
        },
        titleContentColor = Palette.onSurface,
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel", color = Palette.accent) } },
    )
}
