package dev.oxkey.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

private val colors = darkColorScheme(
    primary = Palette.accent,
    onPrimary = Palette.horizonBase,
    background = Palette.horizonBase,
    onBackground = Palette.onSurface,
    surface = Palette.horizonBase,
    onSurface = Palette.onSurface,
    onSurfaceVariant = Palette.onSurfaceMuted,
    outlineVariant = Palette.hairline,
    error = Palette.groupColors(dark = true)[6],
)

private val typography = Typography(
    headlineLarge = TextStyle(fontSize = 34.sp, lineHeight = 40.sp, fontWeight = FontWeight.Bold),
    titleLarge = TextStyle(fontSize = 20.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold),
    titleMedium = TextStyle(fontSize = 17.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium),
    bodyLarge = TextStyle(fontSize = 16.sp, lineHeight = 22.sp),
    bodyMedium = TextStyle(fontSize = 14.sp, lineHeight = 20.sp),
    labelMedium = TextStyle(fontSize = 12.sp, lineHeight = 16.sp, fontWeight = FontWeight.Medium),
)

/** The app is dark only: the Mac app's unlock screen is a dark brand surface and the vault keeps it. */
@Composable
fun OxkeyTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = colors, typography = typography, content = content)
}
