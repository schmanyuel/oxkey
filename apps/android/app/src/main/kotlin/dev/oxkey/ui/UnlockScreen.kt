package dev.oxkey.ui

import android.provider.Settings
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.outlined.Fingerprint
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.produceState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import dev.oxkey.session.RecentDatabase
import androidx.compose.foundation.layout.heightIn
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.theme.Palette
import kotlin.math.roundToInt

/** The "Unlock with fingerprint next time" switch under the password field. */
data class FingerprintOffer(val enabled: Boolean, val onChange: (Boolean) -> Unit)

/**
 * The unlock screen: one centred column, the biometric button as the main control (when
 * [biometric] is given), the master password field below it.
 */
@Composable
fun UnlockScreen(
    session: VaultSession,
    onChooseDatabase: () -> Unit,
    onChooseKeyFile: () -> Unit,
    biometric: (() -> Unit)?,
    fingerprintOffer: FingerprintOffer? = null,
    onUnlocked: (password: String) -> Unit = {},
) {
    val name by session.databaseName.collectAsState()
    val keyFileName by session.keyFileName.collectAsState()
    val error by session.errorMessage.collectAsState()
    val state by session.state.collectAsState()
    // another database starts with an empty field
    var password by remember(name) { mutableStateOf("") }
    // the databases opened before, read off the main thread; again when the current one changes
    val recent by produceState(emptyList<RecentDatabase>(), name) {
        value = withContext(Dispatchers.IO) { session.recentDatabases() }
    }
    var showRecent by remember { mutableStateOf(false) }

    val unlocking = state is SessionState.Unlocking
    val canUnlock = name != null && (password.isNotEmpty() || keyFileName != null) && !unlocking
    fun submit() {
        if (canUnlock) {
            val entered = password
            session.unlock(entered, onUnlocked = { onUnlocked(entered) })
        }
    }

    // A wrong password shakes the field, unless system animations are off.
    val shake = remember { Animatable(0f) }
    val context = LocalContext.current
    LaunchedEffect(error) {
        val animate = Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) > 0f
        if (error != null && animate) {
            for (target in listOf(-12f, 12f, -8f, 8f, 0f)) shake.animateTo(target, tween(50))
        }
    }

    Column(
        Modifier.fillMaxSize().systemBarsPadding().imePadding().padding(horizontal = 32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            name ?: "Oxkey",
            style = MaterialTheme.typography.headlineLarge,
            color = Palette.onSurface,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(12.dp))
        if (name == null) {
            Button(onClick = onChooseDatabase) { Text("Choose Database…") }
        } else {
            Row(
                Modifier
                    .border(BorderStroke(1.dp, Palette.hairline), CircleShape)
                    .background(Palette.card, CircleShape)
                    .clickable(onClick = onChooseDatabase)
                    .padding(horizontal = 14.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(name.orEmpty(), style = MaterialTheme.typography.labelMedium, color = Palette.onSurfaceMuted)
                Text("Change", style = MaterialTheme.typography.labelMedium, color = Palette.accent)
            }
        }
        if (recent.isNotEmpty()) {
            TextButton(onClick = { showRecent = !showRecent }, modifier = Modifier.testTag("recent-toggle")) {
                Text(if (showRecent) "Hide recent" else "Recent…", color = Palette.onSurfaceMuted)
            }
            if (showRecent) {
                val shape = RoundedCornerShape(14.dp)
                Column(Modifier.widthIn(max = 360.dp).fillMaxWidth().border(BorderStroke(1.dp, Palette.hairline), shape).background(Palette.card, shape).clip(shape)) {
                    recent.forEachIndexed { i, r ->
                        if (i > 0) HorizontalDivider(color = Palette.hairline)
                        Text(
                            r.name,
                            style = MaterialTheme.typography.bodyLarge,
                            color = Palette.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("recent-database")
                                .clickable { showRecent = false; session.chooseDatabase(r.uri) }
                                .padding(horizontal = 16.dp, vertical = 14.dp),
                        )
                    }
                }
            }
        }

        Spacer(Modifier.height(36.dp))

        if (biometric != null && name != null) {
            Box(
                Modifier
                    .size(56.dp)
                    .shadow(16.dp, CircleShape, ambientColor = Palette.accent, spotColor = Palette.accent)
                    .background(Color.White.copy(alpha = 0.10f), CircleShape)
                    .border(BorderStroke(1.dp, Color.White.copy(alpha = 0.25f)), CircleShape)
                    .clickable(onClick = biometric)
                    .semantics { contentDescription = "Unlock with fingerprint" },
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Outlined.Fingerprint, contentDescription = null, tint = Palette.accent, modifier = Modifier.size(30.dp))
            }
            Spacer(Modifier.height(8.dp))
            Text("Unlock with fingerprint", style = MaterialTheme.typography.labelMedium, color = Palette.onSurfaceMuted)
            Spacer(Modifier.height(20.dp))
            Row(Modifier.widthIn(max = 360.dp).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                HorizontalDivider(Modifier.weight(1f), color = Palette.hairline)
                Text("or", Modifier.padding(horizontal = 12.dp), style = MaterialTheme.typography.labelMedium, color = Palette.onSurfaceMuted)
                HorizontalDivider(Modifier.weight(1f), color = Palette.hairline)
            }
            Spacer(Modifier.height(20.dp))
        }

        if (name != null) {
            Row(
                Modifier.widthIn(max = 360.dp).fillMaxWidth().offset { IntOffset(shake.value.roundToInt(), 0) },
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedTextField(
                    value = password,
                    onValueChange = { password = it },
                    modifier = Modifier.weight(1f).testTag("password"),
                    placeholder = { Text("Master password") },
                    singleLine = true,
                    enabled = !unlocking,
                    shape = RoundedCornerShape(14.dp),
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { submit() }),
                )
                Box(
                    Modifier
                        .size(56.dp)
                        .background(if (canUnlock) Palette.accent else Palette.accent.copy(alpha = 0.3f), RoundedCornerShape(14.dp)),
                ) {
                    IconButton(onClick = ::submit, enabled = canUnlock, modifier = Modifier.fillMaxSize()) {
                        Icon(Icons.AutoMirrored.Filled.ArrowForward, contentDescription = "Unlock", tint = Palette.horizonBase)
                    }
                }
            }
            error?.let {
                Spacer(Modifier.height(10.dp))
                Text(it, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center)
            }
            // with a key file only when there is a password to keep
            if (fingerprintOffer != null && (keyFileName == null || password.isNotEmpty())) {
                Spacer(Modifier.height(12.dp))
                Row(
                    Modifier.widthIn(max = 360.dp).fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text("Unlock with fingerprint next time", style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted)
                    Switch(
                        checked = fingerprintOffer.enabled,
                        onCheckedChange = fingerprintOffer.onChange,
                        modifier = Modifier.testTag("fingerprint-offer"),
                    )
                }
            }
            Spacer(Modifier.height(24.dp))
            if (keyFileName == null) {
                TextButton(onClick = onChooseKeyFile) { Text("Key File…", color = Palette.onSurfaceMuted) }
            } else {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(keyFileName.orEmpty(), style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted)
                    IconButton(onClick = { session.chooseKeyFile(null) }) {
                        Icon(Icons.Filled.Close, contentDescription = "Remove key file", tint = Palette.onSurfaceMuted)
                    }
                }
            }
        }
    }
}
