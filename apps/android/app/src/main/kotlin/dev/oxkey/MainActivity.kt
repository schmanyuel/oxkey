package dev.oxkey

import android.os.Bundle
import android.view.WindowManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.material3.Text
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import dev.oxkey.session.DatabaseStore
import dev.oxkey.session.SessionState
import dev.oxkey.session.VaultSession
import dev.oxkey.ui.HorizonBackground
import dev.oxkey.ui.UnlockScreen
import dev.oxkey.ui.theme.OxkeyTheme

class MainActivity : FragmentActivity() {
    private val session: VaultSession by viewModels {
        viewModelFactory { initializer { VaultSession(DatabaseStore(applicationContext)) } }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // No screenshots, and a blank thumbnail in the recent apps.
        window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        setContent {
            OxkeyTheme {
                val state by session.state.collectAsState()
                val pickDatabase = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
                    it?.let(session::chooseDatabase)
                }
                val pickKeyFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
                    it?.let(session::chooseKeyFile)
                }
                HorizonBackground(inVault = state is SessionState.Unlocked) {
                    when (state) {
                        is SessionState.Unlocked -> Text("Unlocked") // replaced by the browse screen
                        else -> UnlockScreen(
                            session,
                            onChooseDatabase = { pickDatabase.launch(arrayOf("*/*")) },
                            onChooseKeyFile = { pickKeyFile.launch(arrayOf("*/*")) },
                            biometric = null,
                        )
                    }
                }
            }
        }
    }
}
