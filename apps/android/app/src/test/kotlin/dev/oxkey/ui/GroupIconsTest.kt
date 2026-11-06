package dev.oxkey.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class GroupIconsTest {
    @Test
    fun workMapsToBriefcase() {
        assertEquals(GroupSymbol.Briefcase, groupSymbol("Arbeit"))
        assertEquals(GroupSymbol.Briefcase, groupSymbol("WORK"))
        assertEquals(GroupSymbol.Briefcase, groupSymbol("Work Stuff"))
    }

    @Test
    fun keywordsMatchWholeWordsByPrefix() {
        assertEquals(GroupSymbol.Bank, groupSymbol("Banking"))
        assertEquals(GroupSymbol.Cart, groupSymbol("Shopping"))
        assertEquals(GroupSymbol.Folder, groupSymbol("Cards"))
    }

    @Test
    fun unknownMapsToFolder() {
        assertEquals(GroupSymbol.Folder, groupSymbol("Zebra"))
        assertEquals(GroupSymbol.Folder, groupSymbol(""))
    }

    @Test
    fun sameNameSameColour() {
        assertEquals(groupColorIndex("Banking"), groupColorIndex("Banking"))
        assertEquals(groupColorIndex("Banking"), groupColorIndex("banking"))
    }

    @Test
    fun colourIndexInRange() {
        for (name in listOf("Ünïcødé 🔑", "", "a", "Work")) {
            assertTrue(groupColorIndex(name) in 0..7)
        }
    }

    @Test
    fun colourMatchesTheMacApp() {
        // FNV-1a 32-bit over the lowercased UTF-8 name, modulo the palette size: as in GroupStyle.swift
        var hash = 2166136261u
        for (b in "work".toByteArray()) hash = (hash xor b.toUInt()) * 16777619u
        assertEquals((hash % 8u).toInt(), groupColorIndex("Work"))
    }
}
