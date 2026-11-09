package dev.oxkey.autofill

import android.content.pm.PackageManager

/**
 * Which apps may tell Oxkey the web domain of what they show. Any app can set `webDomain` on its own
 * views, so a login for a website goes only to a known browser, recognised by its package name and
 * the SHA-256 of a signing certificate (uppercase hex pairs separated by colons, as Android and Google list them).
 */
class TrustedBrowsers(private val known: Map<String, Set<String>> = TrustedBrowsersData.known) {
    fun isTrusted(packageName: String, signerDigests: Set<String>): Boolean =
        known[packageName]?.any { it in signerDigests } == true

    /**
     * [isTrusted] for the installed package; false if it is not installed or visible or has no readable signers.
     * A browser that changes its signing key is not trusted until the list is updated (scripts/update-trusted-browsers.sh).
     */
    fun isTrusted(packageManager: PackageManager, packageName: String): Boolean {
        if (packageName !in known) return false
        val signers = try {
            packageManager.getPackageInfo(packageName, PackageManager.GET_SIGNING_CERTIFICATES).signingInfo?.apkContentsSigners
        } catch (e: PackageManager.NameNotFoundException) {
            // not installed, or not visible to us: the manifest's <queries> must list browsers
            null
        } ?: return false
        return isTrusted(packageName, signers.map { digest(it.toByteArray()) }.toSet())
    }

    private fun digest(cert: ByteArray): String =
        java.security.MessageDigest.getInstance("SHA-256").digest(cert).joinToString(":") { "%02X".format(it) }
}
