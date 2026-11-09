package dev.oxkey.autofill

import java.net.URI

/** The host of an entry's URL field (which may lack a scheme), lowercase and without `www.`; null if there is none. */
internal fun hostOf(url: String): String? {
    val trimmed = url.trim()
    if (trimmed.isEmpty()) return null
    val withScheme = if ("://" in trimmed) trimmed else "https://$trimmed"
    return runCatching { URI(withScheme).host }.getOrNull()?.lowercase()?.removePrefix("www.")?.trimEnd('.')?.takeIf(String::isNotEmpty)
}

/** True when the entry's URL is exactly the page's host (not only a parent domain of it). */
internal fun sameHost(entryUrl: String, domain: String): Boolean = hostOf(entryUrl)?.let { it == domain.lowercase().removePrefix("www.") } == true
