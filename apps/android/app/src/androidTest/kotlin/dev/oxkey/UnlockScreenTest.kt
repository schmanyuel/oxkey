package dev.oxkey

import android.content.Context
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTextInput
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.FingerprintOffer
import dev.oxkey.ui.UnlockScreen
import dev.oxkey.ui.theme.OxkeyTheme
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class UnlockScreenTest {
    @get:Rule val rule = createComposeRule()

    private lateinit var session: VaultSession

    @Before
    fun setUp() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        rule.runOnUiThread {
            session = VaultSession(DatabaseStore(context))
            session.chooseDatabase(TestFixtures.copy("kdbx4-password.kdbx"))
        }
    }

    private fun show(biometric: (() -> Unit)? = null, offer: FingerprintOffer? = null) = rule.setContent {
        OxkeyTheme {
            UnlockScreen(session, onChooseDatabase = {}, onChooseKeyFile = {}, biometric = biometric, fingerprintOffer = offer)
        }
    }

    @Test
    fun arrowIsDisabledWithoutPassword() {
        show()
        rule.onNodeWithContentDescription("Unlock").assertIsNotEnabled()
    }

    @Test
    fun typingPasswordAndImeDoneUnlocks() {
        show()
        rule.onNodeWithTag("password").performTextInput("weakbox-test")
        rule.onNodeWithTag("password").performImeAction()
        rule.waitUntil(20_000) { session.state.value is SessionState.Unlocked }
        assertTrue(session.state.value is SessionState.Unlocked)
    }

    @Test
    fun wrongPasswordShowsErrorUnderField() {
        show()
        rule.onNodeWithTag("password").performTextInput("nope")
        rule.onNodeWithContentDescription("Unlock").performClick()
        rule.waitUntil(20_000) {
            rule.onAllNodesWithText("Wrong password or key file").fetchSemanticsNodes().isNotEmpty()
        }
    }

    @Test
    fun showsDatabaseNameAndChange() {
        show()
        // the large title and the chip both carry the name
        rule.onAllNodesWithText("kdbx4-password").assertCountEquals(2)
        rule.onNodeWithText("Change").assertExists()
    }

    @Test
    fun noBiometricButtonWhenNull() {
        show(biometric = null)
        rule.onAllNodesWithContentDescription("Unlock with fingerprint").assertCountEquals(0)
    }

    @Test
    fun biometricButtonShownWhenProvided() {
        show(biometric = {})
        rule.onNodeWithContentDescription("Unlock with fingerprint").assertExists()
        rule.onNodeWithText("or").assertExists()
    }

    @Test
    fun noNewDatabaseLink() {
        show()
        rule.onAllNodesWithText("New Database…").assertCountEquals(0)
    }

    @Test
    fun noFingerprintOfferByDefault() {
        show()
        rule.onAllNodesWithText("Unlock with fingerprint next time").assertCountEquals(0)
    }

    @Test
    fun fingerprintOfferIsShownAndReportsChange() {
        var enabled = false
        show(offer = FingerprintOffer(enabled = false, onChange = { enabled = it }))
        rule.onNodeWithText("Unlock with fingerprint next time").assertExists()
        rule.onNodeWithTag("fingerprint-offer").performClick()
        assertTrue(enabled)
    }
}
