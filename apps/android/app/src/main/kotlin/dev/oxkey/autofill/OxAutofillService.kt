package dev.oxkey.autofill

import android.app.PendingIntent
import android.app.assist.AssistStructure
import android.content.Intent
import android.content.IntentSender
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.os.Build
import android.os.CancellationSignal
import android.service.autofill.AutofillService
import android.service.autofill.FillCallback
import android.service.autofill.FillRequest
import android.service.autofill.FillResponse
import android.service.autofill.SaveCallback
import android.service.autofill.SaveInfo
import android.service.autofill.SaveRequest
import android.view.View
import android.view.autofill.AutofillId
import dev.oxkey.session.DatabaseStore

/**
 * Offers "Autofill with Oxkey" on login fields of web pages in trusted browsers. It reads the screen
 * structure and nothing else: no vault is opened here and no secret is held, [AutofillAuthActivity]
 * does that after the user unlocks. Nothing from the screen is stored or logged.
 */
class OxAutofillService : AutofillService() {
    private val trusted = TrustedBrowsers()

    override fun onFillRequest(request: FillRequest, cancellationSignal: CancellationSignal, callback: FillCallback) {
        // every request must be answered, whatever goes wrong while reading the screen
        val response = try {
            responseFor(request)
        } catch (e: Exception) {
            null
        }
        callback.onSuccess(response)
    }

    private fun responseFor(request: FillRequest): FillResponse? {
        val structure = request.fillContexts.lastOrNull()?.structure ?: return null
        val app = structure.activityComponent?.packageName ?: return null
        val form = FormParser.parse(fieldsOf(structure)) ?: return null
        if (DatabaseStore(applicationContext).lastUri() == null) return null
        val auth = Intent(this, AutofillAuthActivity::class.java)
            .putExtra(AutofillAuthActivity.EXTRA_USERNAME_ID, form.username)
            .putExtra(AutofillAuthActivity.EXTRA_PASSWORD_ID, form.password)
        val domain = form.webDomain
        if (domain != null) {
            // a web page: only a trusted browser may say which site it shows
            if (!isTrustedBrowser(app)) return null
            auth.putExtra(AutofillAuthActivity.EXTRA_DOMAIN, domain)
        } else {
            // a native app: the package name is the identity (the system sets it, an app cannot claim another's)
            auth.putExtra(AutofillAuthActivity.EXTRA_APP, app)
        }
        // mutable: the system adds the request's extras to the intent when it launches it. One sender per
        // request, so a later request (another field or tab) does not cancel one still shown.
        val sender = PendingIntent.getActivity(
            this, request.id, auth, PendingIntent.FLAG_CANCEL_CURRENT or PendingIntent.FLAG_MUTABLE,
        ).intentSender
        val inline = if (Build.VERSION.SDK_INT >= 30) unlockInlinePresentation(this, request.inlineSuggestionsRequest) else null
        return FillResponse.Builder().addDataset(unlockDataset(this, form.username, form.password, sender, inline))
            .also { b -> saveInfo(form.username, form.password)?.let(b::setSaveInfo) }.build()
    }

    // Under the same trust rules as filling the response asks the system to offer saving the login (see saveInfo);
    // the vault is not touched here: the sheet of AutofillSaveActivity unlocks it.
    override fun onSaveRequest(request: SaveRequest, callback: SaveCallback) {
        val sender = try {
            saveSender(request)
        } catch (e: Exception) {
            null
        }
        if (sender != null) callback.onSuccess(sender) else callback.onSuccess()
    }

    private fun isTrustedBrowser(app: String) = trusted.isTrusted(packageManager, app) || isOwnDebugApp(app)

    private fun saveSender(request: SaveRequest): IntentSender? {
        val structure = request.fillContexts.lastOrNull()?.structure ?: return null
        val app = structure.activityComponent?.packageName ?: return null
        val capture = captureLogin(fieldsOf(structure), app, isTrustedBrowser(app)) ?: return null
        val intent = Intent(this, AutofillSaveActivity::class.java).putExtra(AutofillSaveActivity.EXTRA_TOKEN, SaveHandoff.put(capture))
        // immutable and one-shot: the token is the only thing in it, and it works once
        return PendingIntent.getActivity(
            this, System.identityHashCode(capture), intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_ONE_SHOT or PendingIntent.FLAG_CANCEL_CURRENT,
        ).intentSender
    }

    // Debug builds also trust the test APK when it is signed with the same key, so a form in it can stand in
    // for a browser. (Autofill is never offered inside the service's own package, so the app itself cannot be
    // the test client.)
    private fun isOwnDebugApp(app: String) =
        app == "$packageName.test" && applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0 &&
            packageManager.checkSignatures(packageName, app) == PackageManager.SIGNATURE_MATCH

    // The password field is required, so a form without one is never offered; the name field is optional.
    private fun saveInfo(username: AutofillId?, password: AutofillId?): SaveInfo? {
        if (password == null) return null
        return SaveInfo.Builder(SaveInfo.SAVE_DATA_TYPE_USERNAME or SaveInfo.SAVE_DATA_TYPE_PASSWORD, arrayOf(password))
            .apply { username?.let { setOptionalIds(arrayOf(it)) } }
            .setFlags(SaveInfo.FLAG_SAVE_ON_ALL_VIEWS_INVISIBLE)
            .build()
    }

    private fun fieldsOf(structure: AssistStructure): List<FieldNode<AutofillId>> {
        val out = mutableListOf<FieldNode<AutofillId>>()
        fun walk(node: AssistStructure.ViewNode) {
            val id = node.autofillId
            if (id != null && node.visibility == View.VISIBLE && node.autofillType == View.AUTOFILL_TYPE_TEXT) {
                val html = node.htmlInfo?.attributes
                fun attribute(name: String) = html?.firstOrNull { it.first.equals(name, ignoreCase = true) }?.second
                out += FieldNode(
                    id = id,
                    hints = node.autofillHints?.toList().orEmpty(),
                    inputType = node.inputType,
                    htmlType = attribute("type"),
                    htmlAutocomplete = attribute("autocomplete"),
                    idEntry = node.idEntry,
                    hint = node.hint,
                    webDomain = node.webDomain,
                    webScheme = if (Build.VERSION.SDK_INT >= 34) node.webScheme else null,
                    value = node.autofillValue?.takeIf { it.isText }?.textValue?.toString(),
                )
            }
            for (i in 0 until node.childCount) walk(node.getChildAt(i))
        }
        for (i in 0 until structure.windowNodeCount) walk(structure.getWindowNodeAt(i).rootViewNode)
        return out
    }
}
