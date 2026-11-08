package dev.oxkey.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import dev.oxkey.session.message
import dev.oxkey.ui.theme.Palette
import kotlin.math.roundToInt
import uniffi.oxkey_core.GeneratedPassword
import uniffi.oxkey_core.PasswordOptions
import uniffi.oxkey_core.generatePassphrase
import uniffi.oxkey_core.generatePassword

/** Offers a random password or passphrase from the core's generator; [onUse] gets the one on screen. */
@Composable
fun PasswordGeneratorDialog(onUse: (String) -> Unit, onDismiss: () -> Unit) {
    var passphrase by remember { mutableStateOf(false) }
    var length by remember { mutableIntStateOf(20) }
    var words by remember { mutableIntStateOf(5) }
    var lower by remember { mutableStateOf(true) }
    var upper by remember { mutableStateOf(true) }
    var digits by remember { mutableStateOf(true) }
    var symbols by remember { mutableStateOf(true) }
    var unambiguous by remember { mutableStateOf(false) }
    var again by remember { mutableIntStateOf(0) }

    val result = remember(passphrase, length, words, lower, upper, digits, symbols, unambiguous, again) {
        runCatching<GeneratedPassword> {
            if (passphrase) generatePassphrase(words.toUInt(), "-")
            else generatePassword(PasswordOptions(length.toUInt(), lower, upper, digits, symbols, unambiguous))
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Generate password") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(!passphrase, { passphrase = false }, label = { Text("Password") })
                    FilterChip(passphrase, { passphrase = true }, label = { Text("Passphrase") })
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        result.getOrNull()?.password ?: message(result.exceptionOrNull()!!),
                        modifier = Modifier.weight(1f).testTag("generated"),
                        style = MaterialTheme.typography.titleMedium,
                        fontFamily = FontFamily.Monospace,
                        color = if (result.isSuccess) Palette.onSurface else MaterialTheme.colorScheme.error,
                    )
                    IconButton(onClick = { again++ }) {
                        Icon(Icons.Filled.Refresh, contentDescription = "Generate again", tint = Palette.accent)
                    }
                }
                result.getOrNull()?.let {
                    Text("${it.entropyBits.roundToInt()} bits", style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted)
                }
                if (passphrase) {
                    Text("Words: $words", color = Palette.onSurface)
                    Slider(words.toFloat(), { words = it.roundToInt() }, valueRange = 3f..10f, steps = 6)
                } else {
                    Text("Length: $length", color = Palette.onSurface)
                    Slider(length.toFloat(), { length = it.roundToInt() }, valueRange = 8f..64f)
                    Option("Lowercase", lower) { lower = it }
                    Option("Uppercase", upper) { upper = it }
                    Option("Digits", digits) { digits = it }
                    Option("Symbols", symbols) { symbols = it }
                    Option("No look-alikes (Il1O0)", unambiguous) { unambiguous = it }
                }
            }
        },
        confirmButton = {
            TextButton(enabled = result.isSuccess, onClick = { onUse(result.getOrThrow().password) }) { Text("Use", color = Palette.accent) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}

@Composable
private fun Option(label: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Checkbox(checked, onChange)
        Text(label, color = Palette.onSurface, modifier = Modifier.padding(start = 4.dp))
    }
}
