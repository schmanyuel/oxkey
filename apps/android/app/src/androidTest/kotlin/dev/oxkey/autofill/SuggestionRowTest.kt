package dev.oxkey.autofill

import android.content.Context
import android.view.ContextThemeWrapper
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.RemoteViews
import android.widget.TextView
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.R
import org.junit.Assert.assertEquals
import org.junit.Test

/** The dropdown row is inflated by the system from a RemoteViews: it must inflate, in the system's light and dark themes. */
class SuggestionRowTest {
    private val context: Context = InstrumentationRegistry.getInstrumentation().targetContext

    private fun row(theme: Int, background: Int): View {
        val themed = ContextThemeWrapper(context, theme)
        val parent = FrameLayout(themed).apply { setBackgroundColor(background) }
        val views = RemoteViews(context.packageName, R.layout.autofill_item).apply {
            setTextViewText(R.id.autofill_title, "Bank Login")
            setTextViewText(R.id.autofill_subtitle, "alice@example.com")
        }
        val view = views.apply(themed, parent)
        parent.addView(view, ViewGroup.LayoutParams(MATCH, ViewGroup.LayoutParams.WRAP_CONTENT))
        parent.measure(View.MeasureSpec.makeMeasureSpec(900, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED))
        parent.layout(0, 0, parent.measuredWidth, parent.measuredHeight)
        return parent
    }

    @Test
    fun inflatesInLightAndDarkPopups() {
        for ((theme, bg) in listOf(
            android.R.style.Theme_Material_Light to 0xFFFFFFFF.toInt(),
            android.R.style.Theme_Material to 0xFF2B2B2B.toInt(),
        )) {
            val parent = row(theme, bg)
            assertEquals("Bank Login", parent.findViewById<TextView>(R.id.autofill_title).text.toString())
            assertEquals("alice@example.com", parent.findViewById<TextView>(R.id.autofill_subtitle).text.toString())
        }
    }

    private companion object { const val MATCH = ViewGroup.LayoutParams.MATCH_PARENT }
}
