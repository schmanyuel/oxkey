package dev.oxkey.autofill

import android.os.Build
import android.view.HapticFeedbackConstants
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.CubicBezierEasing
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.oxkey.R
import dev.oxkey.ui.theme.Palette
import uniffi.oxkey_core.EntryDetail
import uniffi.oxkey_core.EntrySummary

// A step lighter than the app's base, so the sheet lifts off the scrim; the same warm tint as every other grey.
internal val SheetColor = Color(0xFF181615)
internal val Handle = Color(0x33FFE0C7)
internal val FieldBorder = Color(0x40F2ECE6)
internal val SlideIn = CubicBezierEasing(0.16f, 1f, 0.3f, 1f) // exponential ease-out: quick start, soft landing
internal val SlideOut = CubicBezierEasing(0.5f, 0f, 0.75f, 0f)

/**
 * The unlock UI of [AutofillAuthActivity]: a dim scrim over the app being filled and a bottom sheet that slides in.
 * Tapping the scrim cancels. [visible] drives both the entrance and the exit, so the activity can close the
 * window after the sheet is gone.
 */
@Composable
internal fun AutofillSheet(
    label: String,
    isApp: Boolean,
    ui: AuthUi,
    visible: MutableTransitionState<Boolean>,
    fingerprint: Boolean,
    onPassword: (String) -> Unit,
    onFingerprint: () -> Unit,
    onPick: (EntryDetail) -> Unit,
    onBrowse: () -> Unit,
    onPickAny: (EntrySummary) -> Unit,
    onCancel: () -> Unit,
    keyFileOnly: Boolean = false,
) {
    val view = LocalView.current
    LaunchedEffect(ui is AuthUi.Done) {
        if (ui is AuthUi.Done && Build.VERSION.SDK_INT >= 30) view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
    }
    Box(Modifier.fillMaxSize()) {
        AnimatedVisibility(visibleState = visible, enter = fadeIn(tween(240)), exit = fadeOut(tween(180))) {
            Box(
                Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.56f)).clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClickLabel = "Cancel autofill",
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
                    // a tap on the sheet must not reach the scrim
                    .pointerInput(Unit) { detectTapGestures { } }
                    .semantics { paneTitle = "Autofill with Oxkey" }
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
                Header(label, isApp, ui)
                Spacer(Modifier.height(20.dp))
                AnimatedContent(
                    targetState = ui,
                    // typing and the busy flag change the Password state; only a change of screen crossfades
                    contentKey = { it::class },
                    transitionSpec = { fadeIn(tween(180, delayMillis = 60)) togetherWith fadeOut(tween(100)) },
                    label = "autofill-body",
                ) { state ->
                    when (state) {
                        is AuthUi.Password -> PasswordPrompt(state, fingerprint, keyFileOnly, onPassword, onFingerprint)
                        is AuthUi.Pick -> Column {
                            EntryList(state.entries, onPick)
                            if (state.canBrowse) ShowAll(onBrowse)
                        }
                        is AuthUi.Browse -> BrowseList(state, onPickAny)
                        is AuthUi.Message -> Column {
                            Text(state.text, style = MaterialTheme.typography.bodyLarge, color = Palette.onSurface, modifier = Modifier.testTag("message"))
                            if (state.canBrowse) ShowAll(onBrowse)
                        }
                        is AuthUi.Done -> Spacer(Modifier.height(4.dp))
                    }
                }
                if (ui !is AuthUi.Done) {
                    TextButton(onClick = onCancel, modifier = Modifier.align(Alignment.CenterHorizontally).heightIn(min = 48.dp)) {
                        Text(if (ui is AuthUi.Message) "Close" else "Cancel", color = Palette.onSurfaceMuted)
                    }
                }
            }
        }
    }
}

@Composable
private fun Header(label: String, isApp: Boolean, ui: AuthUi) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        Image(painterResource(R.drawable.ic_oxkey_tile), contentDescription = null, modifier = Modifier.size(44.dp))
        Column(Modifier.weight(1f)) {
            Text(
                label,
                style = MaterialTheme.typography.titleMedium,
                color = Palette.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.testTag("domain"),
            )
            Text(
                when (ui) {
                    is AuthUi.Password -> if (ui.busy) "Unlocking…" else "Unlock Oxkey to fill your login"
                    is AuthUi.Pick -> "Choose a login for this ${if (isApp) "app" else "site"}"
                    is AuthUi.Browse -> if (ui.busy) "Reading login…" else "Any login. It may belong to another ${if (isApp) "app" else "site"}"
                    is AuthUi.Message -> "Nothing to fill"
                    is AuthUi.Done -> "Filled ${ui.title}"
                },
                style = MaterialTheme.typography.bodyMedium,
                color = Palette.onSurfaceMuted,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        AnimatedVisibility(ui is AuthUi.Done, enter = scaleIn(tween(240, easing = SlideIn)) + fadeIn(tween(120))) {
            Box(Modifier.size(32.dp).background(Palette.accent, CircleShape), contentAlignment = Alignment.Center) {
                Icon(Icons.Filled.Check, contentDescription = "Filled", tint = Palette.horizonBase, modifier = Modifier.size(20.dp))
            }
        }
    }
}

@Composable
internal fun PasswordPrompt(
    state: AuthUi.Password,
    fingerprint: Boolean,
    keyFileOnly: Boolean,
    onPassword: (String) -> Unit,
    onFingerprint: () -> Unit,
    action: String = "Unlock and fill",
) {
    var password by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    // with a fingerprint the system prompt comes first; the keyboard would only cover it
    LaunchedEffect(Unit) { if (!fingerprint && !keyFileOnly) focus.requestFocus() }
    val submit = { if ((password.isNotEmpty() || keyFileOnly) && !state.busy) onPassword(password) }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        // a key-file-only database has no password to ask for
        if (!keyFileOnly) OutlinedTextField(
            value = password,
            onValueChange = { password = it },
            modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("password"),
            label = { Text("Master password") },
            singleLine = true,
            enabled = !state.busy,
            isError = state.error != null,
            shape = RoundedCornerShape(14.dp),
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { submit() }),
            colors = OutlinedTextFieldDefaults.colors(
                focusedBorderColor = Palette.accent,
                unfocusedBorderColor = FieldBorder,
                focusedLabelColor = Palette.accent,
                unfocusedLabelColor = Palette.onSurfaceMuted,
                cursorColor = Palette.accent,
                focusedContainerColor = Palette.card,
                unfocusedContainerColor = Palette.card,
            ),
        )
        state.error?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("error")) }
        Button(
            onClick = submit,
            enabled = (password.isNotEmpty() || keyFileOnly) && !state.busy,
            modifier = Modifier.fillMaxWidth().height(52.dp),
            shape = RoundedCornerShape(16.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = Palette.accent,
                contentColor = Palette.horizonBase,
                disabledContainerColor = Palette.accent.copy(alpha = if (state.busy) 0.7f else 0.25f),
                disabledContentColor = Palette.horizonBase.copy(alpha = 0.7f),
            ),
        ) {
            if (state.busy) {
                CircularProgressIndicator(Modifier.size(20.dp), color = Palette.horizonBase, strokeWidth = 2.dp)
            } else {
                Text(if (keyFileOnly) "Unlock with key file and fill" else action, style = MaterialTheme.typography.titleMedium)
            }
        }
        if (fingerprint) {
            TextButton(onClick = onFingerprint, enabled = !state.busy, modifier = Modifier.align(Alignment.CenterHorizontally).heightIn(min = 48.dp)) {
                Text("Use fingerprint", color = Palette.accent)
            }
        }
    }
}

@Composable
internal fun EntryList(entries: List<EntryDetail>, onPick: (EntryDetail) -> Unit) {
    Column(Modifier.heightIn(max = 320.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        entries.forEach { e -> EntryRow(e.title, e.username, e.url) { onPick(e) } }
    }
}

@Composable
private fun EntryRow(title: String, username: String, url: String, onClick: () -> Unit) {
    Column(
        Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(RoundedCornerShape(14.dp)).background(Palette.card)
            .clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 12.dp),
    ) {
        Text(title.ifBlank { "Untitled" }, style = MaterialTheme.typography.bodyLarge, color = Palette.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
        val detail = listOfNotNull(username.takeIf { it.isNotEmpty() }, hostOf(url)).joinToString(" · ")
        if (detail.isNotEmpty()) Text(detail, style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun ShowAll(onBrowse: () -> Unit) {
    TextButton(onClick = onBrowse, modifier = Modifier.heightIn(min = 48.dp).testTag("show-all")) {
        Text("Show all logins", color = Palette.accent)
    }
}

/** Every login of the database with a search field; a tap picks one even if it was not made for this site or app. */
@Composable
private fun BrowseList(state: AuthUi.Browse, onPick: (EntrySummary) -> Unit) {
    var query by remember { mutableStateOf("") }
    val shown = remember(state.entries, query) { filterEntries(state.entries, query) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            modifier = Modifier.fillMaxWidth().testTag("search"),
            label = { Text("Search logins") },
            singleLine = true,
            enabled = !state.busy,
            shape = RoundedCornerShape(14.dp),
            colors = OutlinedTextFieldDefaults.colors(
                focusedBorderColor = Palette.accent,
                unfocusedBorderColor = FieldBorder,
                focusedLabelColor = Palette.accent,
                unfocusedLabelColor = Palette.onSurfaceMuted,
                cursorColor = Palette.accent,
                focusedContainerColor = Palette.card,
                unfocusedContainerColor = Palette.card,
            ),
        )
        Column(Modifier.heightIn(max = 280.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (shown.isEmpty()) Text("No login found.", style = MaterialTheme.typography.bodyMedium, color = Palette.onSurfaceMuted, modifier = Modifier.padding(vertical = 8.dp))
            shown.forEach { e -> EntryRow(e.title, e.username, e.url) { if (!state.busy) onPick(e) } }
        }
    }
}
