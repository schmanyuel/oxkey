package dev.oxkey

import android.net.Uri
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File

/** Copies a core test fixture (an androidTest asset) to the app's cache and returns its file URI. */
object TestFixtures {
    fun copy(asset: String): Uri {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val file = File(instrumentation.targetContext.cacheDir, asset)
        instrumentation.context.assets.open(asset).use { input -> file.outputStream().use { input.copyTo(it) } }
        return Uri.fromFile(file)
    }
}
