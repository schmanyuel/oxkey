package dev.oxkey.ui

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import dev.oxkey.autofill.matchesQuery
import dev.oxkey.ui.theme.Palette

/** How the core writes an Android app into an entry's addresses (the KeePass convention). */
internal const val APP_PREFIX = "androidapp://"

/** The package of an `androidapp://<package>` address, or null for a website. */
internal fun appPackage(url: String): String? = url.trim().takeIf { it.startsWith(APP_PREFIX) }?.removePrefix(APP_PREFIX)

/** The name of the installed app [packageName] as the launcher shows it, or null when it is not installed or not visible. */
internal fun appLabel(pm: PackageManager, packageName: String): String? = try {
    pm.getApplicationLabel(pm.getApplicationInfo(packageName, 0)).toString()
} catch (e: PackageManager.NameNotFoundException) {
    null
}

internal class InstalledApp(val label: String, val packageName: String)

/** The apps with a launcher icon (the manifest's `<queries>` make them visible), by name, without Oxkey itself. */
internal fun launchableApps(context: Context): List<InstalledApp> {
    val pm = context.packageManager
    val launcher = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
    return pm.queryIntentActivities(launcher, 0)
        .map { it.activityInfo.packageName }
        .distinct()
        .filter { it != context.packageName }
        .map { InstalledApp(appLabel(pm, it) ?: it, it) }
        .sortedBy { it.label.lowercase() }
}

/** Lists the installed apps with a search field; [onPick] gets the chosen app's package. */
@Composable
internal fun AppPickerDialog(onPick: (String) -> Unit, onDismiss: () -> Unit) {
    val context = LocalContext.current
    val apps = remember { launchableApps(context) }
    var query by remember { mutableStateOf("") }
    val shown = apps.filter { matchesQuery(query, it.label, it.packageName) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Choose an app") },
        text = {
            Column {
                SearchField(query, { query = it })
                if (shown.isEmpty()) {
                    Text("No app found.", color = Palette.onSurfaceMuted, modifier = Modifier.padding(top = 16.dp))
                }
                LazyColumn(Modifier.heightIn(max = 360.dp).padding(top = 8.dp).testTag("app-list")) {
                    items(shown, key = { it.packageName }) { app ->
                        Column {
                            HorizontalDivider(color = Palette.hairline)
                            Column(Modifier.fillMaxWidth().clickable { onPick(app.packageName) }.padding(vertical = 10.dp)) {
                                Text(app.label, style = MaterialTheme.typography.bodyLarge, color = Palette.onSurface)
                                Text(app.packageName, style = MaterialTheme.typography.labelSmall, color = Palette.onSurfaceMuted)
                            }
                        }
                    }
                }
            }
        },
        titleContentColor = Palette.onSurface,
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel", color = Palette.accent) } },
    )
}
