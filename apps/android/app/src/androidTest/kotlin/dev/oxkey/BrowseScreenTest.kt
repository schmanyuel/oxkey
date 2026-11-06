package dev.oxkey

import android.content.Context
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.BrowseScreen
import dev.oxkey.ui.theme.OxkeyTheme
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class BrowseScreenTest {
    @get:Rule val rule = createComposeRule()

    private lateinit var session: VaultSession
    private val opened = mutableListOf<String>()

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
                BrowseScreen(session, session.state.value as SessionState.Unlocked, onOpenEntry = { opened += it })
            }
        }
    }

    @Test
    fun topLevelListsAllEntriesAndGroups() {
        rule.onNodeWithText("All Entries").assertExists()
        rule.onNodeWithText("Email").assertExists()
        rule.onNodeWithText("Banking").assertExists()
    }

    @Test
    fun allEntriesShowsFiveEntries() {
        rule.onNodeWithText("All Entries").performClick()
        rule.onAllNodesWithTag("entry-row").assertCountEquals(5)
    }

    @Test
    fun emailGroupShowsTwoEntries() {
        rule.onNodeWithText("Email").performClick()
        rule.onAllNodesWithTag("entry-row").assertCountEquals(2)
    }

    @Test
    fun searchBankFindsBankLogin() {
        rule.onNodeWithTag("search").performTextInput("Bank")
        rule.onAllNodesWithTag("entry-row").assertCountEquals(1)
        rule.onNodeWithText("Bank Login").assertExists()
    }

    @Test
    fun unicodeEntryIsFound() {
        rule.onNodeWithTag("search").performTextInput("Ünï")
        rule.onAllNodesWithTag("entry-row").assertCountEquals(1)
    }

    @Test
    fun tappingAnEntryOpensIt() {
        rule.onNodeWithTag("search").performTextInput("Bank")
        rule.onNodeWithText("Bank Login").performClick()
        rule.runOnIdle { assert(opened.size == 1) }
    }

    @Test
    fun subgroupDrillsDown() {
        rule.onNodeWithText("Banking").performClick()
        rule.onNodeWithText("Cards").performClick()
        rule.onAllNodesWithTag("entry-row").assertCountEquals(1)
    }
}
