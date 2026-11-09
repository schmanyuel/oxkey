package dev.oxkey.autofill

import android.content.Context
import android.content.IntentSender
import android.os.Build
import android.service.autofill.Dataset
import android.service.autofill.InlinePresentation
import android.view.autofill.AutofillId
import android.view.autofill.AutofillValue
import android.widget.RemoteViews
import dev.oxkey.R
import uniffi.oxkey_core.EntryDetail

private fun presentation(context: Context, title: String, subtitle: String) =
    RemoteViews(context.packageName, R.layout.autofill_item).apply {
        setTextViewText(R.id.autofill_title, title)
        setTextViewText(R.id.autofill_subtitle, subtitle)
    }

/**
 * The suggestion shown while the vault is locked. It carries no entry: tapping it runs
 * [authentication], which unlocks and returns the dataset with the values ([filled]).
 */
@Suppress("DEPRECATION")
fun unlockDataset(
    context: Context,
    username: AutofillId?,
    password: AutofillId?,
    authentication: IntentSender,
    inline: InlinePresentation? = null,
): Dataset =
    Dataset.Builder(presentation(context, "Oxkey", "Unlock to fill your login")).apply {
        // a dataset that needs authentication has no values yet; the ids say which fields it is for
        username?.let { setValue(it, null) }
        password?.let { setValue(it, null) }
        setAuthentication(authentication)
        if (inline != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) setInlinePresentation(inline)
    }.build()

/** The values of [entry] for the fields that were found; empty values are not written. */
@Suppress("DEPRECATION")
fun filled(context: Context, entry: EntryDetail, username: AutofillId?, password: AutofillId?): Dataset =
    Dataset.Builder(presentation(context, entry.title.ifBlank { "Oxkey" }, entry.username)).apply {
        if (username != null && entry.username.isNotEmpty()) setValue(username, AutofillValue.forText(entry.username))
        if (password != null && entry.password.isNotEmpty()) setValue(password, AutofillValue.forText(entry.password))
    }.build()
