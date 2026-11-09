package dev.oxkey.autofill

import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The real check against the real package manager: the app must be allowed to see the browsers at all. */
class TrustedBrowsersDeviceTest {
    private val pm = InstrumentationRegistry.getInstrumentation().targetContext.packageManager

    @Test
    fun theInstalledChromeIsTrusted() {
        assertTrue(TrustedBrowsers().isTrusted(pm, "com.android.chrome"))
    }

    @Test
    fun anInstalledAppThatIsNoBrowserIsNot() {
        assertFalse(TrustedBrowsers().isTrusted(pm, "com.android.settings"))
    }

    @Test
    fun aPackageThatIsNotInstalledIsNot() {
        assertFalse(TrustedBrowsers().isTrusted(pm, "org.mozilla.firefox.nope"))
    }
}
