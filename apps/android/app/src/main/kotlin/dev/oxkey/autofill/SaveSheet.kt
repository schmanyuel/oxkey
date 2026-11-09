package dev.oxkey.autofill

import android.os.Build
import android.view.HapticFeedbackConstants
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.oxkey.R
import dev.oxkey.ui.theme.Palette
import uniffi.oxkey_core.EntrySummary

/** What the save sheet shows. */
internal sealed interface SaveUi {
    /** Unlocking Oxkey: fingerprint or master password. */
    data class Unlock(val state: AuthUi.Password = AuthUi.Password()) : SaveUi

    /** The login is new ([SaveStep.Save]) or differs from an entry ([SaveStep.Update]); the user decides. */
    data class Confirm(val step: SaveStep, val username: String, val busy: Boolean = false, val error: String? = null) : SaveUi

    data class Message(val text: String) : SaveUi

    /** Written to the file: the sheet confirms it for a moment, then slides away. */
    data class Done(val title: String, val detail: String) : SaveUi
}

/**
 * The UI of [AutofillSaveActivity]: the bottom sheet of [AutofillSheet] (same scrim, surface and motion) asking to
 * save a login that was submitted in the app behind it. Tapping the scrim cancels.
 */
@Composable
internal fun SaveSheet(
    label: String,
    ui: SaveUi,
    visible: MutableTransitionState<Boolean>,
    fingerprint: Boolean,
    keyFileOnly: Boolean,
    onPassword: (String) -> Unit,
    onFingerprint: () -> Unit,
    onSave: () -> Unit,
    onUpdate: (EntrySummary) -> Unit,
    onCancel: () -> Unit,
) {
    val view = LocalView.current
    LaunchedEffect(ui is SaveUi.Done) {
        if (ui is SaveUi.Done && Build.VERSION.SDK_INT >= 30) view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
    }
    Box(Modifier.fillMaxSize()) {
        AnimatedVisibility(visibleState = visible, enter = fadeIn(tween(240)), exit = fadeOut(tween(180))) {
            Box(
                Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.56f)).clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClickLabel = "Cancel saving",
                    onClick = onCancel,
                ),
            )
        }
        AnimatedVisibility(
            visibleState = visible,
            modifier = Modifier.align(Alignment.BottomCenter),
            enter = slideInVertically(tween(320, easing = SlideIn)) { it } + fadeIn(tween(180)),
            exit = slideOutVertically(tween(200, easing = SlideOut)) { it } + fadeOut(tween(160)),
        ) {
            Column(
                Modifier
                    .widthIn(max = 560.dp)
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp))
                    .background(SheetColor)
                    .pointerInput(Unit) { detectTapGestures { } }
                    .semantics { paneTitle = "Save login with Oxkey" }
                    .navigationBarsPadding()
                    .imePadding()
                    .animateContentSize(tween(220, easing = SlideIn))
                    .padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 12.dp),
            ) {
                Box(
                    Modifier.align(Alignment.CenterHorizontally).size(width = 36.dp, height = 4.dp)
                        .background(Handle, RoundedCornerShape(2.dp)),
                )
                Spacer(Modifier.height(16.dp))
                SaveHeader(label, ui)
                Spacer(Modifier.height(20.dp))
                AnimatedContent(
                    targetState = ui,
                    // typing and the busy flag change a state; only a change of screen crossfades
                    contentKey = { it::class },
                    transitionSpec = { fadeIn(tween(180, delayMillis = 60)) togetherWith fadeOut(tween(100)) },
                    label = "save-body",
                ) { state ->
                    when (state) {
                        is SaveUi.Unlock -> PasswordPrompt(state.state, fingerprint, keyFileOnly, onPassword, onFingerprint, action = "Unlock")
                        is SaveUi.Confirm -> Confirm(state, label, onSave, onUpdate)
                        is SaveUi.Message -> Text(state.text, style = MaterialTheme.typography.bodyLarge, color = Palette.onSurface, modifier = Modifier.testTag("message"))
                        is SaveUi.Done -> Spacer(Modifier.height(4.dp))
                    }
                }
                if (ui !is SaveUi.Done) {
                    TextButton(onClick = onCancel, modifier = Modifier.align(Alignment.CenterHorizontally).heightIn(min = 48.dp)) {
                        Text(if (ui is SaveUi.Message) "Close" else "Not now", color = Palette.onSurfaceMuted)
                    }
                }
            }
        }
    }
}

@Composable
private fun SaveHeader(label: String, ui: SaveUi) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        Image(painterResource(R.drawable.ic_oxkey_tile), contentDescription = null, modifier = Modifier.size(44.dp))
        Column(Modifier.weight(1f)) {
            Text(
                when (ui) {
                    is SaveUi.Confirm -> if (ui.step is SaveStep.Update) "Update password?" else "Save login"
                    is SaveUi.Done -> ui.title
                    else -> label
                },
                style = MaterialTheme.typography.titleMedium,
                color = Palette.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.testTag("title"),
            )
            Text(
                when (ui) {
                    is SaveUi.Unlock -> if (ui.state.busy) "Unlocking…" else "Unlock Oxkey to save this login"
                    is SaveUi.Confirm -> if (ui.busy) "Saving…" else label
                    is SaveUi.Message -> "Nothing saved"
                    is SaveUi.Done -> ui.detail
                },
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.onSurfaceMuted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        AnimatedVisibility(ui is SaveUi.Done, enter = scaleIn(tween(240, easing = SlideIn)) + fadeIn(tween(120))) {
            Box(Modifier.size(32.dp).background(Palette.accent, CircleShape), contentAlignment = Alignment.Center) {
                Icon(Icons.Filled.Check, contentDescription = "Saved", tint = Palette.horizonBase, modifier = Modifier.size(20.dp))
            }
        }
    }
}

@Composable
private fun Confirm(state: SaveUi.Confirm, label: String, onSave: () -> Unit, onUpdate: (EntrySummary) -> Unit) {
    val step = state.step
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (step is SaveStep.Update && step.candidates.size > 1) {
            Text("Which login changed?", style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted)
            Column(Modifier.heightIn(max = 320.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                step.candidates.forEach { Candidate(it, enabled = !state.busy) { onUpdate(it) } }
            }
        } else {
            val candidate = (step as? SaveStep.Update)?.candidates?.firstOrNull()
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(Palette.card).padding(horizontal = 16.dp, vertical = 12.dp)) {
                Text(
                    candidate?.title?.ifBlank { null } ?: state.username.ifEmpty { "No username" },
                    style = MaterialTheme.typography.bodyLarge, color = Palette.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                Text(
                    if (candidate != null) listOf(candidate.username, "new password").filter { it.isNotEmpty() }.joinToString(" · ") else label,
                    style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        state.error?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("error")) }
        if (step is SaveStep.Save || (step is SaveStep.Update && step.candidates.size == 1)) {
            PrimaryButton(if (step is SaveStep.Save) "Save login" else "Update password", state.busy) {
                if (step is SaveStep.Update) onUpdate(step.candidates.single()) else onSave()
            }
        }
        if (step is SaveStep.Update) {
            TextButton(onClick = onSave, enabled = !state.busy, modifier = Modifier.align(Alignment.CenterHorizontally).heightIn(min = 48.dp)) {
                Text("Save as a new login", color = Palette.accent)
            }
        }
    }
}

@Composable
private fun PrimaryButton(text: String, busy: Boolean, onClick: () -> Unit) {
    Button(
        onClick = onClick,
        enabled = !busy,
        modifier = Modifier.fillMaxWidth().height(52.dp).testTag("primary"),
        shape = RoundedCornerShape(16.dp),
        colors = ButtonDefaults.buttonColors(
            containerColor = Palette.accent,
            contentColor = Palette.horizonBase,
            disabledContainerColor = Palette.accent.copy(alpha = 0.7f),
            disabledContentColor = Palette.horizonBase.copy(alpha = 0.7f),
        ),
    ) {
        if (busy) CircularProgressIndicator(Modifier.size(20.dp), color = Palette.horizonBase, strokeWidth = 2.dp)
        else Text(text, style = MaterialTheme.typography.titleMedium)
    }
}

@Composable
private fun Candidate(entry: EntrySummary, enabled: Boolean, onClick: () -> Unit) {
    Column(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(14.dp)).background(Palette.card)
            .clickable(enabled = enabled, onClick = onClick).padding(horizontal = 16.dp, vertical = 12.dp),
    ) {
        Text(entry.title.ifBlank { "Untitled" }, style = MaterialTheme.typography.bodyLarge, color = Palette.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
        val detail = listOfNotNull(entry.username.takeIf { it.isNotEmpty() }, hostOf(entry.url)).joinToString(" · ")
        if (detail.isNotEmpty()) Text(detail, style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
