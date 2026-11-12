package dev.oxkey.autofill

import android.content.Context
import android.content.pm.verify.domain.DomainVerificationManager
import android.content.pm.verify.domain.DomainVerificationUserState
import android.os.Build
import java.net.URI

/** The host of an entry's URL field (which may lack a scheme), lowercase and without `www.`; null if there is none. */
internal fun hostOf(url: String): String? {
    val trimmed = url.trim()
    if (trimmed.isEmpty()) return null
    val withScheme = if ("://" in trimmed) trimmed else "https://$trimmed"
    return runCatching { URI(withScheme).host }.getOrNull()?.lowercase()?.removePrefix("www.")?.trimEnd('.')?.takeIf(String::isNotEmpty)
}

/**
 * The hosts the app [packageName] has verified App Links for (Android 12+, read locally, no network).
 * Only a domain that serves an `assetlinks.json` naming the app's signature is verified, so an app cannot
 * claim a site it does not belong to. Wildcards lose their `*.`. Empty when unknown or not visible.
 */
internal fun verifiedHosts(context: Context, packageName: String): List<String> {
    if (Build.VERSION.SDK_INT < 31) return emptyList()
    return runCatching {
        val state = context.getSystemService(DomainVerificationManager::class.java)
            .getDomainVerificationUserState(packageName) ?: return emptyList()
        state.hostToStateMap.filterValues { it == DomainVerificationUserState.DOMAIN_STATE_VERIFIED }.keys
            .map { it.removePrefix("*.") }.distinct()
    }.getOrDefault(emptyList())
}
