package dev.oxkey.autofill

import android.os.Build
import android.os.Bundle
import android.util.Size
import android.view.inputmethod.InlineSuggestionsRequest
import android.widget.inline.InlinePresentationSpec
import androidx.annotation.RequiresApi
import androidx.autofill.inline.UiVersions
import androidx.autofill.inline.v1.InlineSuggestionUi
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

/** The chip builds from a keyboard's request without a keyboard; no request or a style we cannot draw gives none. */
@SdkSuppress(minSdkVersion = 30)
@RequiresApi(Build.VERSION_CODES.R)
class InlineChipTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    private fun request(style: Bundle) =
        InlineSuggestionsRequest.Builder(
            listOf(InlinePresentationSpec.Builder(Size(100, 40), Size(800, 120)).setStyle(style).build()),
        ).setMaxSuggestionCount(3).build()

    @Test
    fun buildsWithKeyboardStyle() {
        val style = UiVersions.newStylesBuilder().addStyle(InlineSuggestionUi.newStyleBuilder().build()).build()
        assertNotNull(unlockInlinePresentation(context, request(style)))
    }

    @Test
    fun noneWithoutRequestOrSupportedStyle() {
        assertNull(unlockInlinePresentation(context, null))
        assertNull(unlockInlinePresentation(context, request(Bundle.EMPTY)))
    }
}
