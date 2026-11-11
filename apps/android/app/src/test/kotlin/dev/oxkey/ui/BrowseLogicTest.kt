package dev.oxkey.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import uniffi.oxkey_core.EntryIcon
import uniffi.oxkey_core.EntrySummary
import uniffi.oxkey_core.GroupNode

class BrowseLogicTest {
    private fun entry(id: String, title: String = id) = EntrySummary(
        id = id, title = title, username = "", url = "", icon = EntryIcon.Builtin(0u),
        hasTotp = false, hasPasskey = false, hasSshKey = false,
    )

    private fun group(id: String, name: String, entries: List<EntrySummary> = emptyList(), children: List<GroupNode> = emptyList()) =
        GroupNode(id = id, name = name, icon = EntryIcon.Builtin(48u), children = children, entries = entries)

    private val bin = group("bin", "Recycle Bin", listOf(entry("deleted")))
    private val cards = group("cards", "Cards", listOf(entry("visa")))
    private val banking = group("banking", "Banking", listOf(entry("bank")), listOf(cards))
    private val email = group("email", "Email", listOf(entry("m1"), entry("m2")))
    private val root = group("root", "Demo", listOf(entry("note")), listOf(bin, email, banking))

    @Test
    fun recycleBinIsLastAndHasNoCount() {
        val rows = topLevelGroups(root, "bin")
        assertEquals(listOf("email", "banking", "bin"), rows.map { it.id })
        assertNull(rows.last().count)
        assertEquals(true, rows.last().isRecycleBin)
    }

    @Test
    fun countIncludesSubgroups() {
        assertEquals(2, entryCount(banking))
        assertEquals(2, topLevelGroups(root, "bin").first { it.id == "banking" }.count)
    }

    @Test
    fun allEntriesSkipsRecycleBinAndIncludesRootEntries() {
        assertEquals(setOf("note", "m1", "m2", "bank", "visa"), allEntries(root, "bin").map { it.id }.toSet())
    }

    @Test
    fun noRecycleBinMeansEverythingCounts() {
        assertEquals(6, allEntries(root, null).size)
    }

    @Test
    fun findGroupFindsNestedGroups() {
        assertEquals("Cards", findGroup(root, "cards")?.name)
        assertNull(findGroup(root, "nope"))
    }

    @Test
    fun entriesKnowTheirGroupName() {
        val names = groupNamesByEntry(root)
        assertEquals("Demo", names["note"])
        assertEquals("Email", names["m2"])
        assertEquals("Cards", names["visa"])
    }

    @Test
    fun aGroupCanMoveEverywhereExceptIntoItselfItsParentAndTheBin() {
        // cards sits in banking: not into banking (its parent), not into itself, not into the bin
        assertEquals(listOf("root", "email"), moveTargets(root, "cards", "bin").map { it.id })
        // banking holds cards: neither it nor its subgroup are targets; the root is its parent
        assertEquals(listOf("email"), moveTargets(root, "banking", "bin").map { it.id })
        assertEquals(listOf(0, 1, 1), moveTargets(root, "unknown", "bin").map { it.depth }.take(3))
    }

    @Test
    fun theParentAndThePathOfAGroup() {
        assertEquals("banking", parentOf(root, "cards")?.id)
        assertEquals("root", parentOf(root, "email")?.id)
        assertNull(parentOf(root, "root"))
        assertEquals(listOf("banking", "cards"), groupPath(root, "cards"))
        assertEquals(emptyList<String>(), groupPath(root, "root"))
        assertNull(groupPath(root, "nope"))
    }
}
