package dev.oxkey

import android.content.Context
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import dev.oxkey.session.AutoLock
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test

class AutoLockTest {
    @get:Rule val rule = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext
    private lateinit var session: VaultSession
    private lateinit var owner: LifecycleOwner
    private lateinit var registry: LifecycleRegistry

    @Before
    fun setUp() {
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        instrumentation.runOnMainSync {
            session = VaultSession(DatabaseStore(context))
            session.chooseDatabase(TestFixtures.copy("kdbx4-password.kdbx"))
            session.unlock("weakbox-test")
            owner = object : LifecycleOwner {
                override val lifecycle: Lifecycle get() = registry
            }
            registry = LifecycleRegistry(owner)
            registry.handleLifecycleEvent(Lifecycle.Event.ON_START)
        }
        rule.waitUntil(20_000) { session.state.value is SessionState.Unlocked }
    }

    private fun autoLock(delay: Long): AutoLock {
        var a: AutoLock? = null
        instrumentation.runOnMainSync { a = AutoLock(session, owner, delay) }
        return a!!
    }

    private fun event(e: Lifecycle.Event) = instrumentation.runOnMainSync { registry.handleLifecycleEvent(e) }

    @Test
    fun locksAfterDelayInBackground() {
        autoLock(150)
        event(Lifecycle.Event.ON_STOP)
        Thread.sleep(600)
        assertEquals(SessionState.Locked, session.state.value)
    }

    @Test
    fun returningBeforeDelayKeepsUnlocked() {
        autoLock(500)
        event(Lifecycle.Event.ON_STOP)
        Thread.sleep(100)
        event(Lifecycle.Event.ON_START)
        Thread.sleep(900)
        assertTrue(session.state.value is SessionState.Unlocked)
    }

    @Test
    fun screenOffLocksImmediately() {
        val lock = autoLock(60_000)
        instrumentation.runOnMainSync { lock.onScreenOff() }
        assertEquals(SessionState.Locked, session.state.value)
    }

    @Test
    fun lockingLeavesTheEntryScreen() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            // the activity picked the remembered fixture database
            rule.waitUntil(20_000) { rule.onAllNodesWithTag("password").fetchSemanticsNodes().isNotEmpty() }
            rule.onNodeWithTag("password").performTextInput("weakbox-test")
            rule.onNodeWithContentDescription("Unlock").performClick()
            rule.waitUntil(20_000) { rule.onAllNodesWithText("All Entries").fetchSemanticsNodes().isNotEmpty() }
            rule.onNodeWithText("All Entries").performClick()
            rule.onAllNodesWithTag("entry-row")[0].performClick()
            // the entry screen has no search field
            rule.waitUntil(5_000) { rule.onAllNodesWithTag("search").fetchSemanticsNodes().isEmpty() }
            scenario.onActivity { ViewModelProvider(it)[VaultSession::class.java].lock() }
            rule.waitUntil(5_000) { rule.onAllNodesWithTag("password").fetchSemanticsNodes().isNotEmpty() }
            rule.onAllNodesWithTag("entry-row").assertCountEquals(0)
            rule.onAllNodesWithText("All Entries").assertCountEquals(0)
        }
    }
}
