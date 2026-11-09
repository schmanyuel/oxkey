package dev.oxkey.autofill

import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import dev.oxkey.ui.theme.OxkeyTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test

/** The save sheet in its states: what it asks, and that its controls call back. */
class SaveSheetTest {
    @get:Rule val rule = createComposeRule()

    private val passwords = mutableListOf<String>()
    private var saves = 0
    private var updates = mutableListOf<String>()
    private var cancels = 0

    private fun show(ui: SaveUi, label: String = "bank.example") = rule.setContent {
        OxkeyTheme {
            SaveSheet(
                label = label, ui = ui, visible = MutableTransitionState(true), fingerprint = false, keyFileOnly = false,
                onPassword = { passwords += it }, onFingerprint = {}, onSave = { saves++ },
                onUpdate = { updates += it.id }, onCancel = { cancels++ },
            )
        }
    }

    @Test
    fun unlockTakesThePasswordFromTheField() {
        show(SaveUi.Unlock())
        rule.onNodeWithTag("password").performTextInput("weakbox-test")
        rule.onNodeWithText("Unlock").performClick()
        assertEquals(listOf("weakbox-test"), passwords)
    }

    @Test
    fun aNewLoginAsksToSave() {
        show(SaveUi.Confirm(SaveStep.Save, "me"))
        // the title and the button say the same; the button comes last
        rule.onAllNodesWithText("Save login").onLast().performClick()
        rule.waitForIdle()
        assertEquals(1, saves)
    }

    @Test
    fun aMessageCanBeClosed() {
        show(SaveUi.Message("This database is read-only, so the login can't be saved."))
        rule.onNodeWithText("Close").performClick()
        assertEquals(1, cancels)
    }

    @Test
    fun doneConfirmsTheSave() {
        show(SaveUi.Done("Login saved", "bank.example"))
        rule.onNodeWithText("Login saved").assertExists()
    }
}
