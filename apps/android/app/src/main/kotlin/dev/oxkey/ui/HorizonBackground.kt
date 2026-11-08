package dev.oxkey.ui

import android.provider.Settings
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import dev.oxkey.ui.theme.Palette

/**
 * "Horizont": near-black with an orange glow. Locked, a strong source sits at the top and drifts
 * slowly, with a faint one from the bottom edge. In the vault it sinks to the bottom and quiets
 * down. The drift stays still when animations are turned off in the system settings.
 */
@Composable
fun HorizonBackground(
    modifier: Modifier = Modifier,
    inVault: Boolean = false,
    content: @Composable BoxScope.() -> Unit,
) {
    val context = LocalContext.current
    val animate = Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) > 0f
    val drift by rememberInfiniteTransition(label = "drift").animateFloat(
        initialValue = -0.04f,
        targetValue = 0.04f,
        animationSpec = infiniteRepeatable(tween(10_000, easing = FastOutSlowInEasing), RepeatMode.Reverse),
        label = "drift",
    )
    val offset = if (animate) drift else 0f
    // the glow moves from the lock screen's look to the vault's over a moment, instead of switching
    val vault by animateFloatAsState(if (inVault) 1f else 0f, tween(if (animate) 700 else 0, easing = FastOutSlowInEasing), label = "vault")
    Box(
        modifier
            .fillMaxSize()
            .background(Palette.horizonBase)
            .drawBehind {
                val w = size.width
                val h = size.height
                fun glow(alpha: Float, center: Offset, radius: Float) = Brush.radialGradient(
                    colors = listOf(Palette.accent.copy(alpha = alpha), Color.Transparent),
                    center = center,
                    radius = radius,
                )
                // bottom source: faint on the unlock screen, the main one in the vault
                drawRect(glow(0.10f + 0.22f * vault, Offset(w * 0.5f, h * (1.1f - 0.05f * vault)), w * (0.6f + 0.75f * vault)))
                // top source, only while locked
                if (vault < 1f) drawRect(glow(0.30f * (1f - vault), Offset(w * (0.5f + offset), 0f), w * 0.6f))
            },
        content = content,
    )
}
