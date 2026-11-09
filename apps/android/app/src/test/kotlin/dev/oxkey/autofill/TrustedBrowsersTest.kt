package dev.oxkey.autofill

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TrustedBrowsersTest {
    private val chromeCert = "AA:BB"
    private val trust = TrustedBrowsers(mapOf("com.browser" to setOf(chromeCert)))

    @Test
    fun aKnownBrowserWithItsCertificateIsTrusted() {
        assertTrue(trust.isTrusted("com.browser", setOf(chromeCert)))
    }

    @Test
    fun theNameAloneIsNotEnough() {
        assertFalse(trust.isTrusted("com.browser", setOf("CC:DD")))
        assertFalse(trust.isTrusted("com.browser", emptySet()))
    }

    @Test
    fun anUnknownAppIsNotTrustedEvenWithAKnownCertificate() {
        assertFalse(trust.isTrusted("com.evil", setOf(chromeCert)))
    }

    @Test
    fun anyMatchingSignerIsEnough() {
        assertTrue(trust.isTrusted("com.browser", setOf("CC:DD", chromeCert)))
    }

    @Test
    fun theBundledListHasTheCommonBrowsers() {
        val real = TrustedBrowsers()
        for (pkg in listOf("com.android.chrome", "org.mozilla.firefox", "com.brave.browser")) {
            assertTrue(pkg, TrustedBrowsersData.known.containsKey(pkg))
        }
        // and nothing else gets in by name
        assertFalse(real.isTrusted("com.android.chrome", setOf("00")))
    }
}
