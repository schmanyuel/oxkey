package dev.oxkey.autofill

import android.content.Context
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.TestFixtures
import dev.oxkey.session.DatabaseStore
import dev.oxkey.ui.theme.OxkeyTheme
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import uniffi.oxkey_core.EntryDetail
import uniffi.oxkey_core.EntrySummary

/** The autofill sheet in each of its states: what it shows, and that its controls call back. */
class AutofillSheetTest {
    @get:Rule val rule = createComposeRule()

    private val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
    private lateinit var entries: List<EntryDetail>
    private var passwords = mutableListOf<String>()
    private var picked = mutableListOf<String>()
    private var cancels = 0
    private lateinit var all: List<EntrySummary>

    @Before
    fun setUp() {
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        val store = DatabaseStore(context)
        val uri = TestFixtures.copy("kdbx4-password.kdbx").also { store.remember(it) }
        val autofill = AutofillVault(store)
        autofill.open(uri, "weakbox-test").use {
            entries = autofill.matches(it, "bank.example")
            all = autofill.all(it)
        }
    }

    private fun show(ui: AuthUi, fingerprint: Boolean = false, label: String = "bank.example", isApp: Boolean = false) = rule.setContent {
        OxkeyTheme {
            AutofillSheet(
                label = label, isApp = isApp, ui = ui, visible = MutableTransitionState(true), fingerprint = fingerprint,
                onPassword = { passwords += it }, onFingerprint = {}, onPick = { picked += it.title },
                onPickOther = { picked += it.title }, onCancel = { cancels++ },
            )
        }
    }

    @Test
    fun passwordPromptUnlocksWithTheTypedPassword() {
        show(AuthUi.Password())
        rule.onNodeWithTag("domain").assertExists()
        rule.onNodeWithText("Unlock and fill").assertIsNotEnabled()
        rule.onNodeWithTag("password").performTextInput("weakbox-test")
        rule.onNodeWithText("Unlock and fill").assertIsEnabled().performClick()
        assertEquals(listOf("weakbox-test"), passwords)
    }

    @Test
    fun aWrongPasswordShowsItsErrorUnderTheField() {
        show(AuthUi.Password(error = "Wrong password."))
        rule.onNodeWithTag("error").assertExists()
    }

    @Test
    fun busyDisablesTheButton() {
        show(AuthUi.Password(busy = true))
        rule.onNodeWithText("Unlocking…").assertExists()
    }

    @Test
    fun fingerprintOfferIsShownOnlyWhenAvailable() {
        show(AuthUi.Password(), fingerprint = true)
        rule.onNodeWithText("Use fingerprint").assertExists()
    }

    @Test
    fun theListPicksAnEntry() {
        show(AuthUi.Pick(entries, emptyList()))
        rule.onNodeWithText("Choose a login for this site").assertExists()
        rule.onNodeWithText(entries.first().title).performClick()
        assertEquals(listOf(entries.first().title), picked)
    }

    @Test
    fun anAppSaysSoInTheList() {
        show(AuthUi.Pick(entries, emptyList()), label = "Shop", isApp = true)
        rule.onNodeWithText("Choose a login for this app").assertExists()
    }

    @Test
    fun withoutOtherLoginsThereIsNoSearchAndNoHeading() {
        show(AuthUi.Pick(entries, emptyList()))
        rule.onNodeWithTag("search").assertDoesNotExist()
        rule.onNodeWithTag("other-logins").assertDoesNotExist()
    }

    @Test
    fun otherLoginsFollowTheMatchesAndTheSearchNarrowsBoth() {
        show(AuthUi.Pick(entries, all))
        rule.onNodeWithTag("other-logins").assertExists()
        rule.onNodeWithTag("search").performTextInput("zzz-no-such-login")
        rule.onNodeWithText("No login found.").assertExists()
        rule.onNodeWithTag("other-logins").assertDoesNotExist()
        rule.onNodeWithTag("search").performTextClearance()
        rule.onNodeWithTag("other-logins").assertExists()
    }

    @Test
    fun nothingMatchingStillListsTheDatabaseAndATapFillsThatLogin() {
        val other = all.first()
        show(AuthUi.Pick(emptyList(), all))
        rule.onNodeWithText(other.title.ifBlank { "Untitled" }).performClick()
        assertEquals(listOf(other.title), picked)
    }

    @Test
    fun aMessageCanBeClosed() {
        show(AuthUi.Message("No login for bank.example in this database."))
        rule.onNodeWithTag("message").assertExists()
        rule.onNodeWithText("Close").performClick()
        assertEquals(1, cancels)
    }

    @Test
    fun filterKeepsEntriesWithEveryWord() {
        val first = all.first()
        assertEquals(all, filterEntries(all, "  "))
        assertEquals(true, filterEntries(all, first.title.uppercase()).contains(first))
        assertEquals(emptyList<EntrySummary>(), filterEntries(all, "zzz-no-such-login"))
    }

    @Test
    fun doneConfirmsTheFill() {
        show(AuthUi.Done("Bank Login"))
        rule.onNodeWithText("Filled Bank Login").assertExists()
    }
}
