package dev.oxkey

import android.content.Context
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertNotEquals
import org.junit.Rule
import org.junit.Test

class PickerTest {
    @get:Rule val rule = createEmptyComposeRule()

    @Test
    fun choosingADatabaseOpensThePickerInsteadOfCrashing() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        context.getSharedPreferences("oxkey-database", Context.MODE_PRIVATE).edit().clear().commit()
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            rule.onNodeWithText("Choose Database…").performClick()
            // the system picker covers the app: it stops, it does not die
            rule.waitUntil(10_000) { scenario.state == Lifecycle.State.CREATED }
            assertNotEquals(Lifecycle.State.DESTROYED, scenario.state)
        }
    }
}
