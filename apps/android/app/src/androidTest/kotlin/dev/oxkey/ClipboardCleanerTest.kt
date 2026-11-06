package dev.oxkey

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.ClipboardCleaner
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test

class ClipboardCleanerTest {
    // the rule keeps an activity in the foreground: Android only lets a focused app read the clipboard
    @get:Rule val rule = createComposeRule()

    private val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
    private val clipboard = context.getSystemService(ClipboardManager::class.java)

    private fun clipText(): String? {
        var text: String? = null
        rule.runOnUiThread { text = clipboard.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.text?.toString() }
        return text
    }

    private fun cleaner(timeout: Long): ClipboardCleaner {
        var c: ClipboardCleaner? = null
        rule.runOnUiThread { c = ClipboardCleaner(context, timeout) }
        return c!!
    }

    @Test
    fun copyPutsTextOnClipboard() {
        val cleaner = cleaner(60_000)
        rule.runOnUiThread { cleaner.copySensitive("Password", "s3cret") }
        assertEquals("s3cret", clipText())
        rule.runOnUiThread { cleaner.close() }
    }

    @Test
    fun clipboardClearsAfterTimeout() {
        val cleaner = cleaner(300)
        rule.runOnUiThread { cleaner.copySensitive("Password", "s3cret") }
        Thread.sleep(1_200)
        rule.waitForIdle()
        assertNull(clipText())
        rule.runOnUiThread { cleaner.close() }
    }

    @Test
    fun clipboardNotClearedIfSomethingElseWasCopied() {
        val cleaner = cleaner(600)
        rule.runOnUiThread { cleaner.copySensitive("Password", "s3cret") }
        Thread.sleep(150)
        rule.runOnUiThread { clipboard.setPrimaryClip(ClipData.newPlainText("other", "from elsewhere")) }
        Thread.sleep(1_500)
        rule.waitForIdle()
        assertEquals("from elsewhere", clipText())
        rule.runOnUiThread { cleaner.close() }
    }
}
