package dev.oxkey.autofill

import android.text.InputType
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class FormParserTest {
    private fun node(
        id: String,
        hints: List<String> = emptyList(),
        inputType: Int = InputType.TYPE_CLASS_TEXT,
        htmlType: String? = null,
        htmlAutocomplete: String? = null,
        idEntry: String? = null,
        hint: String? = null,
        webDomain: String? = null,
        webScheme: String? = null,
    ) = FieldNode(id, hints, inputType, htmlType, htmlAutocomplete, idEntry, hint, webDomain, webScheme)

    private val password = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD

    @Test
    fun autofillHintsWin() {
        val form = FormParser.parse(listOf(node("u", hints = listOf("username")), node("p", hints = listOf("password"))))!!
        assertEquals("u", form.username)
        assertEquals("p", form.password)
    }

    @Test
    fun aPasswordInputTypeIsAPassword() {
        val form = FormParser.parse(listOf(node("name"), node("secret", inputType = password)))!!
        assertEquals("secret", form.password)
        assertEquals("name", form.username)
    }

    @Test
    fun htmlAttributesIdentifyTheFields() {
        val form = FormParser.parse(
            listOf(node("a", htmlAutocomplete = "username"), node("b", htmlType = "password")),
        )!!
        assertEquals("a", form.username)
        assertEquals("b", form.password)
    }

    @Test
    fun theUsernameIsTheLastFieldBeforeThePassword() {
        val form = FormParser.parse(listOf(node("search"), node("who"), node("p", inputType = password)))!!
        assertEquals("who", form.username)
    }

    @Test
    fun anEmailFieldIsAUsernameEvenAfterThePassword() {
        val form = FormParser.parse(
            listOf(node("p", inputType = password), node("mail", inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS)),
        )!!
        assertEquals("mail", form.username)
    }

    @Test
    fun resourceNamesAreTheLastResort() {
        val form = FormParser.parse(listOf(node("x", idEntry = "login_user_input"), node("y", idEntry = "pass_field")))!!
        assertEquals("x", form.username)
        assertEquals("y", form.password)
    }

    @Test
    fun aUsernameAloneIsAForm() {
        val form = FormParser.parse(listOf(node("u", hints = listOf("emailAddress"))))!!
        assertEquals("u", form.username)
        assertNull(form.password)
    }

    @Test
    fun aSignUpFormIsLeftAlone() {
        assertNull(FormParser.parse(listOf(node("u", hints = listOf("username")), node("p", hints = listOf("newPassword")))))
        assertNull(FormParser.parse(listOf(node("p", htmlAutocomplete = "new-password"))))
    }

    @Test
    fun aChangePasswordFormFillsTheCurrentPasswordOnly() {
        val form = FormParser.parse(
            listOf(node("old", hints = listOf("password")), node("new", hints = listOf("newPassword"))),
        )!!
        assertEquals("old", form.password)
    }

    @Test
    fun nothingLoginLikeIsNoForm() {
        assertNull(FormParser.parse(listOf(node("q", hint = "Search"), node("n", idEntry = "note"))))
        assertNull(FormParser.parse(emptyList<FieldNode<String>>()))
    }

    @Test
    fun theWebDomainComesFromTheFirstNodeThatHasOne() {
        val form = FormParser.parse(
            listOf(node("u", hints = listOf("username")), node("p", hints = listOf("password"), webDomain = "Example.com")),
        )!!
        assertEquals("example.com", form.webDomain)
        assertNull(FormParser.parse(listOf(node("p", hints = listOf("password"))))!!.webDomain)
    }

    @Test
    fun blankWebDomainsCountAsNone() {
        assertNull(FormParser.parse(listOf(node("p", hints = listOf("password"), webDomain = " ")))!!.webDomain)
    }

    @Test
    fun fieldsOfDifferentDomainsAreNotFilled() {
        // a cross-origin iframe next to the page: the login of one must not go into the other
        assertNull(
            FormParser.parse(
                listOf(node("u", hints = listOf("username"), webDomain = "bank.com"), node("p", hints = listOf("password"), webDomain = "evil.com")),
            ),
        )
    }

    @Test
    fun theDomainIsTheOneOfTheChosenFields() {
        val form = FormParser.parse(
            listOf(node("p", hints = listOf("password"), webDomain = "bank.com"), node("other", webDomain = "ads.example")),
        )!!
        assertEquals("bank.com", form.webDomain)
    }

    @Test
    fun onlyHttpsPagesAreFilled() {
        assertNull(FormParser.parse(listOf(node("p", hints = listOf("password"), webDomain = "bank.com", webScheme = "http"))))
        assertEquals("bank.com", FormParser.parse(listOf(node("p", hints = listOf("password"), webDomain = "bank.com", webScheme = "https")))!!.webDomain)
        // older Android versions do not report the scheme
        assertEquals("bank.com", FormParser.parse(listOf(node("p", hints = listOf("password"), webDomain = "bank.com")))!!.webDomain)
    }

    @Test
    fun aDomainThatIsNotAHostIsRefused() {
        for (bad in listOf("bank.com/login", "user@bank.com", "bank.com:8080", "bank .com", "https://bank.com")) {
            assertNull(bad, FormParser.parse(listOf(node("p", hints = listOf("password"), webDomain = bad))))
        }
        assertEquals("bücher.example", FormParser.parse(listOf(node("p", hints = listOf("password"), webDomain = "Bücher.example")))!!.webDomain)
    }

    @Test
    fun wordsThatContainPassOrNewAreNotPasswordFields() {
        assertNull(FormParser.parse(listOf(node("x", idEntry = "passport_number"), node("y", idEntry = "newsletter"))))
        assertEquals("p", FormParser.parse(listOf(node("p", idEntry = "loginPassword")))!!.password)
        assertNull(FormParser.parse(listOf(node("p", idEntry = "newPassword"))))
        assertNull(FormParser.parse(listOf(node("p", idEntry = "confirm_pass"))))
    }
}
