package dev.oxkey.autofill

import android.text.InputType

/**
 * One editable text field of the screen being filled, as the service read it from the
 * `AssistStructure`. [id] is the system's `AutofillId`; the parser only hands it back, which keeps
 * it testable without the framework. Only visible fields that have an id are passed in, in tree order.
 */
class FieldNode<T : Any>(
    val id: T,
    val hints: List<String> = emptyList(),
    val inputType: Int = 0,
    val htmlType: String? = null,
    val htmlAutocomplete: String? = null,
    val idEntry: String? = null,
    val hint: String? = null,
    val webDomain: String? = null,
    /** `https` or `http`; null where Android does not report it (before Android 14). */
    val webScheme: String? = null,
    /** The text in the field; only read when a form was submitted (see [captureLogin]). */
    val value: String? = null,
)

/** The fields to fill. [webDomain] is lowercase, null when the screen is not a web page. */
class LoginForm<T : Any>(val username: T?, val password: T?, val webDomain: String?)

object FormParser {
    // matched against lowercase words (camelCase and snake_case split), so "passport" or "newsletter" are not
    // password or new-password fields
    private val namedPassword = Regex("""\bpass(word|wd|code)?\b""")
    private val namedUser = Regex("user|login|e-?mail|account")
    private val namedNew = Regex("""\b(new|confirm|repeat|retype|again)\b""")
    private val camelHump = Regex("([a-z])([A-Z])")
    private val host = Regex("""^[\p{L}\p{N}]([\p{L}\p{N}._-]*[\p{L}\p{N}])?$""")

    /** The login fields among [nodes], or null when there is nothing to fill (or it is a sign-up form). */
    fun <T : Any> parse(nodes: List<FieldNode<T>>): LoginForm<T>? {
        val password = nodes.firstOrNull { isCurrentPassword(it) }
        // a sign-up form (a new password and no current one) is not for filling a saved login
        if (password == null && nodes.any { isNewPassword(it) }) return null
        val username = findUsername(nodes, password)
        if (password == null && username == null) return null
        // the fields to fill must belong to one page: an iframe of another site next to the page must
        // not get this page's login, and a page that says it is plain http gets nothing
        val chosen = listOfNotNull(username, password)
        if (chosen.any { it.webScheme != null && !it.webScheme.equals("https", ignoreCase = true) }) return null
        val domains = chosen.mapNotNull { it.webDomain?.trim()?.lowercase()?.takeIf(String::isNotEmpty) }.distinct()
        if (domains.size > 1 || domains.any { !host.matches(it) }) return null
        return LoginForm(username?.id, password?.id, domains.singleOrNull())
    }

    /** Whether the form has a field for choosing a new password (sign-up or change-password form). */
    fun <T : Any> hasNewPassword(nodes: List<FieldNode<T>>): Boolean = nodes.any { isNewPassword(it) || named(it, namedNew) && isPassword(it) }

    private fun tokens(autocomplete: String?) = autocomplete?.lowercase()?.split(' ', '\t')?.filter { it.isNotEmpty() }.orEmpty()

    private fun isNewPassword(n: FieldNode<*>): Boolean =
        "newPassword" in n.hints || "new-password" in tokens(n.htmlAutocomplete)

    private fun isPassword(n: FieldNode<*>): Boolean {
        val variation = n.inputType and InputType.TYPE_MASK_VARIATION
        val isTextClass = n.inputType and InputType.TYPE_MASK_CLASS == InputType.TYPE_CLASS_TEXT
        return "password" in n.hints || isNewPassword(n) ||
            (isTextClass && (
                variation == InputType.TYPE_TEXT_VARIATION_PASSWORD ||
                    variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD ||
                    variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD
                )) ||
            n.htmlType.equals("password", ignoreCase = true) ||
            "current-password" in tokens(n.htmlAutocomplete) ||
            named(n, namedPassword) && !named(n, namedNew)
    }

    /** A password field that is not for choosing a new password. */
    private fun isCurrentPassword(n: FieldNode<*>): Boolean = isPassword(n) && !isNewPassword(n) && !named(n, namedNew)

    private fun named(n: FieldNode<*>, pattern: Regex): Boolean =
        listOfNotNull(n.idEntry, n.hint).any { pattern.containsMatchIn(it.replace(camelHump, "$1 $2").replace('_', ' ').lowercase()) }

    private fun isExplicitUsername(n: FieldNode<*>): Boolean {
        val variation = n.inputType and InputType.TYPE_MASK_VARIATION
        return "username" in n.hints || "emailAddress" in n.hints ||
            tokens(n.htmlAutocomplete).any { it == "username" || it == "email" } ||
            (n.inputType and InputType.TYPE_MASK_CLASS == InputType.TYPE_CLASS_TEXT &&
                (variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS || variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS))
    }

    private fun <T : Any> findUsername(nodes: List<FieldNode<T>>, password: FieldNode<T>?): FieldNode<T>? {
        val others = nodes.filter { it !== password && !isPassword(it) }
        others.firstOrNull { isExplicitUsername(it) }?.let { return it }
        if (password != null) {
            // a plain text field right before the password field is the name field of the form
            val before = nodes.takeWhile { it !== password }.filter { !isPassword(it) }
            return before.lastOrNull()
        }
        return others.firstOrNull { named(it, namedUser) }
    }
}
