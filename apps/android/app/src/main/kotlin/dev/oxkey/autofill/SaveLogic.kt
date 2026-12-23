package dev.oxkey.autofill

import java.security.SecureRandom
import java.util.Base64
import uniffi.oxkey_core.EntrySummary
import uniffi.oxkey_core.LoginCheck
import uniffi.oxkey_core.LoginDraft

/**
 * A login the user submitted, as read from the screen: on a web page ([domain]) or in a native app ([app]);
 * exactly one of them is set.
 */
class LoginCapture(val domain: String?, val app: String?, val username: String, val password: String) {
    /** The identity the core matches entries against: the https page, or `androidapp://<package>`. */
    val url: String get() = domain?.let { "https://$it" } ?: "androidapp://$app"

    // not a data class: the password must not end up in a log by accident
    override fun toString() = "LoginCapture($url)"
}

/**
 * The login in a submitted form, or null when there is nothing to offer: no password typed, a sign-up form,
 * a page that is not https, or a page that only an untrusted app claims to show. Same trust rules as filling:
 * a web page only counts in a trusted browser ([browserTrusted]); a native app is identified by its package
 * name, which the system sets.
 */
fun <T : Any> captureLogin(fields: List<FieldNode<T>>, app: String, browserTrusted: Boolean): LoginCapture? {
    // a change-password form holds the old and the new password; which one to store is not clear, so offer nothing
    if (FormParser.hasNewPassword(fields)) return null
    val form = FormParser.parse(fields) ?: return null
    val password = fields.firstOrNull { it.id == form.password }?.value?.takeIf { it.isNotEmpty() } ?: return null
    val username = fields.firstOrNull { it.id == form.username }?.value?.trim().orEmpty()
    return when {
        // a browser that does not say which site it shows must not be saved as an app
        form.webDomain == null -> if (browserTrusted) null else LoginCapture(null, app, username, password)
        browserTrusted -> LoginCapture(form.webDomain, null, username, password)
        else -> null
    }
}

/** What the sheet asks after the vault was checked. */
sealed interface SaveStep {
    /** Nothing to ask: the login is in the database already. */
    data object Nothing : SaveStep

    data object Save : SaveStep

    /** Update the password of one of [candidates] (the user picks when there are several). */
    data class Update(val candidates: List<EntrySummary>) : SaveStep
}

fun stepFor(check: LoginCheck): SaveStep = when (check) {
    // adding the URL to a known login is only offered in the browser extension
    LoginCheck.New, is LoginCheck.KnownElsewhere -> SaveStep.Save
    is LoginCheck.Unchanged -> SaveStep.Nothing
    is LoginCheck.Changed -> SaveStep.Update(check.candidates)
    // only with a generated entry, which a fill never reports; treated like a plain check
    is LoginCheck.Generated -> SaveStep.Nothing
    is LoginCheck.ReplacesExisting -> SaveStep.Update(check.candidates)
}

/** [entryId] null creates an entry titled [title] (the core names it after the site when blank). */
fun loginDraft(capture: LoginCapture, entryId: String?, title: String? = null) = LoginDraft(
    url = capture.url,
    title = title,
    username = capture.username,
    password = capture.password,
    groupId = null,
    entryId = entryId,
)

/**
 * Hands a captured login from [OxAutofillService] to [AutofillSaveActivity] inside the app's process. The
 * PendingIntent carries only a random token: the password never goes into an Intent, which the system keeps
 * and may show in task state. An unclaimed login expires and is dropped; it is gone once claimed.
 */
object SaveHandoff {
    private const val TTL_MS = 120_000L
    private val pending = HashMap<String, Pair<Long, LoginCapture>>()
    private val random = SecureRandom()

    @Synchronized
    fun put(capture: LoginCapture, now: Long = System.currentTimeMillis()): String {
        pending.values.removeAll { now - it.first > TTL_MS }
        val token = Base64.getUrlEncoder().withoutPadding().encodeToString(ByteArray(16).also(random::nextBytes))
        pending[token] = now to capture
        return token
    }

    @Synchronized
    fun take(token: String?, now: Long = System.currentTimeMillis()): LoginCapture? {
        pending.values.removeAll { now - it.first > TTL_MS }
        val entry = token?.let { pending.remove(it) } ?: return null
        return entry.second.takeIf { now - entry.first <= TTL_MS }
    }
}
