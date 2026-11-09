package dev.oxkey.autofill

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.BlendMode
import android.graphics.drawable.Icon
import android.os.Build
import android.service.autofill.InlinePresentation
import android.view.inputmethod.InlineSuggestionsRequest
import androidx.annotation.RequiresApi
import androidx.autofill.inline.UiVersions
import androidx.autofill.inline.v1.InlineSuggestionUi
import dev.oxkey.MainActivity
import dev.oxkey.R

/**
 * The locked "Oxkey" suggestion as a keyboard chip (Android 11+, e.g. Gboard): the Oxkey mark, the title
 * and a subtitle, no secret. Null when the request has no inline specs, the keyboard's style is not one this
 * library can draw (v1), or anything fails: the dropdown presentation then stays the only one.
 */
fun unlockInlinePresentation(context: Context, request: InlineSuggestionsRequest?): InlinePresentation? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R || request == null) return null
    return try {
        buildUnlockChip(context, request)
    } catch (e: Exception) {
        null
    }
}

@RequiresApi(Build.VERSION_CODES.R)
private fun buildUnlockChip(context: Context, request: InlineSuggestionsRequest): InlinePresentation? {
    // the keyboard sends one spec per slot (the last one repeats); the first slot is enough for one chip
    val spec = request.inlinePresentationSpecs.firstOrNull() ?: return null
    if (request.maxSuggestionCount < 1) return null
    if (UiVersions.INLINE_UI_VERSION_1 !in UiVersions.getVersions(spec.style)) return null
    // shown when the user long-presses the chip to see who offers it
    val attribution = PendingIntent.getActivity(
        context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
    )
    val content = InlineSuggestionUi.newContentBuilder(attribution)
        .setTitle("Oxkey")
        .setSubtitle("Unlock to fill")
        .setStartIcon(Icon.createWithResource(context, R.drawable.ic_oxkey_tile).setTintBlendMode(BlendMode.DST))
        .setContentDescription("Oxkey, unlock to fill your login")
        .build()
    return InlinePresentation(content.slice, spec, false)
}
