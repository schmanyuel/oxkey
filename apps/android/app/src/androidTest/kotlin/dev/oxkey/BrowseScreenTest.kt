package dev.oxkey

import android.content.Context
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertHeightIsAtLeast
import androidx.compose.ui.test.assertHeightIsEqualTo
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.click
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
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
    private lateinit var shown: androidx.compose.runtime.MutableState<SessionState.Unlocked>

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
        shown = androidx.compose.runtime.mutableStateOf(session.state.value as SessionState.Unlocked)
        rule.setContent {
            OxkeyTheme {
                BrowseScreen(session, shown.value, onOpenEntry = { opened += it })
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
    fun searchFieldIsAQuietPillInsideALargeTouchTarget() {
        rule.onNodeWithTag("search-pill").assertHeightIsEqualTo(36.dp)
        rule.onNodeWithTag("search-field").assertHeightIsAtLeast(48.dp)
    }

    @Test
    fun tappingBesideThePillFocusesTheField() {
        // the 6 dp above the pill belong to the touch target
        rule.onNodeWithTag("search-field").performTouchInput { click(Offset(width / 2f, 2.dp.toPx())) }
        rule.onNodeWithTag("search").assertIsFocused()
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

    @Test
    fun duplicateEntryIdsDoNotCrash() {
        // importers and merges can leave two entries with the same UUID
        val twin = uniffi.oxkey_core.EntrySummary(
            id = "same", title = "Twin", username = "", url = "", icon = uniffi.oxkey_core.EntryIcon.Builtin(0u),
            hasTotp = false, hasPasskey = false, hasSshKey = false,
        )
        val root = uniffi.oxkey_core.GroupNode(
            id = "r", name = "Dupes", icon = uniffi.oxkey_core.EntryIcon.Builtin(48u), children = emptyList(),
            entries = listOf(twin, twin),
        )
        rule.runOnUiThread { shown.value = SessionState.Unlocked(root, null) }
        rule.onNodeWithText("All Entries").performClick()
        rule.onAllNodesWithTag("entry-row").assertCountEquals(2)
    }
}
