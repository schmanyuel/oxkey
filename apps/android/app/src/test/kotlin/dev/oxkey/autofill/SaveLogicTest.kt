package dev.oxkey.autofill

import android.text.InputType
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.oxkey_core.LoginCheck

class SaveLogicTest {
    private val password = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD

    private fun user(value: String? = "me", domain: String? = null) =
        FieldNode("u", hints = listOf("username"), webDomain = domain, value = value)

    private fun pass(value: String? = "secret", domain: String? = null, hints: List<String> = emptyList()) =
        FieldNode("p", hints = hints, inputType = password, webDomain = domain, value = value)

    @Test
    fun aWebLoginInATrustedBrowserIsCaptured() {
        val c = captureLogin(listOf(user(" me ", "Example.com"), pass(domain = "example.com")), "org.browser", true)!!
        assertEquals("https://example.com", c.url)
        assertEquals("me", c.username)
        assertEquals("secret", c.password)
        assertNull(c.app)
    }

    @Test
    fun aWebLoginInAnUntrustedAppIsIgnored() {
        assertNull(captureLogin(listOf(user(domain = "example.com"), pass(domain = "example.com")), "evil.app", false))
    }

    @Test
    fun aNativeAppLoginIsIdentifiedByItsPackage() {
        val c = captureLogin(listOf(user(), pass()), "com.example.app", false)!!
        assertEquals("androidapp://com.example.app", c.url)
        assertNull(c.domain)
    }

    @Test
    fun nothingTypedMeansNothingToSave() {
        assertNull(captureLogin(listOf(user(), pass(value = "")), "com.example.app", false))
        assertNull(captureLogin(listOf(user(), pass(value = null)), "com.example.app", false))
    }

    @Test
    fun signUpFormsAndPlainHttpAreIgnored() {
        assertNull(captureLogin(listOf(user(), pass(hints = listOf("newPassword"))), "com.example.app", false))
        val http = FieldNode("p", inputType = password, webDomain = "example.com", webScheme = "http", value = "x")
        assertNull(captureLogin(listOf(http), "org.browser", true))
    }

    @Test
    fun aChangePasswordFormOffersNothing() {
        val old = FieldNode("old", inputType = password, value = "old-secret")
        val new = FieldNode("new", hints = listOf("newPassword"), inputType = password, value = "new-secret")
        assertNull(captureLogin(listOf(user(), old, new), "com.example.app", false))
    }

    @Test
    fun aTrustedBrowserThatNamesNoSiteIsNotSavedAsAnApp() {
        assertNull(captureLogin(listOf(user(), pass()), "com.android.chrome", true))
    }

    @Test
    fun anUnclaimedCaptureIsDroppedWhenAnythingIsTakenAfterItsTime() {
        val c = LoginCapture("example.com", null, "me", "pw")
        val token = SaveHandoff.put(c, now = 0)
        assertNull(SaveHandoff.take("no-such-token", now = 200_000)) // purges the expired one too
        assertNull(SaveHandoff.take(token, now = 200_000))
    }

    @Test
    fun aNameIsOptional() {
        assertEquals("", captureLogin(listOf(pass()), "com.example.app", false)!!.username)
    }

    @Test
    fun theCaptureDoesNotPrintThePassword() {
        assertTrue("secret" !in captureLogin(listOf(user(), pass()), "com.example.app", false).toString())
    }

    @Test
    fun theCheckDecidesWhatToAsk() {
        assertEquals(SaveStep.Save, stepFor(LoginCheck.New))
        assertEquals(SaveStep.Nothing, stepFor(LoginCheck.Unchanged("1")))
        assertEquals(SaveStep.Update(emptyList()), stepFor(LoginCheck.Changed(emptyList())))
    }

    @Test
    fun theDraftCreatesOrUpdates() {
        val c = LoginCapture(null, "com.example.app", "me", "pw")
        val create = loginDraft(c, null, "Example")
        assertEquals("androidapp://com.example.app", create.url)
        assertNull(create.entryId)
        assertEquals("Example", create.title)
        assertEquals("id1", loginDraft(c, "id1").entryId)
    }

    @Test
    fun aHandedOverLoginIsTakenOnceAndExpires() {
        val c = LoginCapture("example.com", null, "me", "pw")
        val token = SaveHandoff.put(c, now = 0)
        assertEquals(c, SaveHandoff.take(token, now = 1000))
        assertNull(SaveHandoff.take(token, now = 1000))
        val late = SaveHandoff.put(c, now = 0)
        assertNull(SaveHandoff.take(late, now = 200_000))
        assertNull(SaveHandoff.take(null))
        assertNotEquals(SaveHandoff.put(c), SaveHandoff.put(c))
    }
}
