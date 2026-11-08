package dev.oxkey

import android.content.Context
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextClearance
import androidx.compose.ui.test.performTextInput
import androidx.test.platform.app.InstrumentationRegistry
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.BrowseScreen
import dev.oxkey.ui.theme.OxkeyTheme
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class GroupsTest {
    @get:Rule val rule = createComposeRule()

    private lateinit var session: VaultSession

    @Before
    fun setUp() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        rule.runOnUiThread {
            session = VaultSession(DatabaseStore(context))
            session.chooseDatabase(TestFixtures.copy("kdbx4-password.kdbx"))
            session.unlock("weakbox-test")
        }
        rule.waitUntil(20_000) { session.state.value is SessionState.Unlocked }
        rule.setContent {
            OxkeyTheme {
                val state by session.state.collectAsState()
                (state as? SessionState.Unlocked)?.let { BrowseScreen(session, it, onOpenEntry = {}) }
            }
        }
    }

    @Test
    fun aNewGroupAppearsInTheList() {
        rule.onNodeWithContentDescription("New group").performClick()
        rule.onNodeWithTag("group-name").performTextInput("Travel Docs")
        rule.onNodeWithText("Create").performClick()
        rule.onNodeWithText("Travel Docs").assertExists()
    }

    @Test
    fun aGroupCanBeRenamedFromItsPage() {
        rule.onNodeWithText("Email").performClick()
        rule.onNodeWithContentDescription("Rename group").performClick()
        rule.onNodeWithTag("group-name").performTextClearance()
        rule.onNodeWithTag("group-name").performTextInput("Post")
        rule.onNodeWithText("Save").performClick()
        rule.onAllNodesWithText("Post").assertCountEquals(1)
    }

    @Test
    fun deletingAGroupAsksFirstThenMovesItToTheBin() {
        rule.onNodeWithText("Email").performClick()
        rule.onNodeWithContentDescription("Delete group").performClick()
        rule.onNodeWithText("Move to the recycle bin?").assertExists()
        rule.onNodeWithText("Move").performClick()
        rule.waitUntil(5_000) { rule.onAllNodesWithText("Email").fetchSemanticsNodes().isEmpty() }
    }
}
