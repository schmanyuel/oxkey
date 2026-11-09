package dev.oxkey.ui.theme

import androidx.compose.ui.graphics.Color

/** Oxkey colours. Values mirror the Mac app (`HorizonBackground.swift`, `GroupStyle.swift`). */
object Palette {
    /** Warm near-black: every grey is tinted the same way, so nothing reads as system grey. */
    val horizonBase = Color(0xFF0E0D0D)
    val accent = Color(0xFFF08A4B)

    /** Vault surfaces: a faint warm tint instead of neutral grey. */
    val card = Color(red = 1f, green = 0.90f, blue = 0.82f, alpha = 0.04f)

    /** Search field: barely lighter than a card row, a bit more while it has focus. */
    val field = Color(red = 1f, green = 0.90f, blue = 0.82f, alpha = 0.05f)
    val fieldFocused = Color(red = 1f, green = 0.90f, blue = 0.82f, alpha = 0.08f)
    val hairline = Color(red = 1f, green = 0.88f, blue = 0.78f, alpha = 0.075f)
    val onSurface = Color(0xFFF2ECE6)
    val onSurfaceMuted = Color(0xFFA89F97)

    // light value (about 3:1 on a light surface), dark value
    private val groupPairs = listOf(
        0xFF2F76B8 to 0xFF6AA8E0, // blue
        0xFF6F55C4 to 0xFFA18CE6, // purple
        0xFF2E8F58 to 0xFF6CC492, // green
        0xFF228F8F to 0xFF5EC4C4, // teal
        0xFFA87A00 to 0xFFE5B53A, // yellow
        0xFFBE4A86 to 0xFFE07BB0, // pink
        0xFFC04A38 to 0xFFE07A6A, // red
        0xFFB86A1F to 0xFFE39A55, // orange
    )

    fun groupColors(dark: Boolean): List<Color> =
        groupPairs.map { (light, darkValue) -> Color(if (dark) darkValue else light) }
}
