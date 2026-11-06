package dev.oxkey.ui.theme

import org.junit.Assert.assertEquals
import org.junit.Test

class PaletteTest {
    @Test
    fun eightDistinctColoursPerAppearance() {
        for (dark in listOf(true, false)) {
            val colours = Palette.groupColors(dark)
            assertEquals(8, colours.size)
            assertEquals(8, colours.distinct().size)
        }
    }
}
