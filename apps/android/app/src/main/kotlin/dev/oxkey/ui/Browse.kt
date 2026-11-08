package dev.oxkey.ui

import uniffi.oxkey_core.EntrySummary
import uniffi.oxkey_core.GroupNode

/** One row of the top-level list. [count] is null for the recycle bin. */
data class GroupRowModel(val id: String, val name: String, val count: Int?, val isRecycleBin: Boolean)

/** Entries in [group] and all its subgroups. */
fun entryCount(group: GroupNode): Int = group.entries.size + group.children.sumOf(::entryCount)

/** The root's subgroups, with the recycle bin last. Entries directly in the root show under All Entries. */
fun topLevelGroups(root: GroupNode, recycleBinId: String?): List<GroupRowModel> {
    val (bin, others) = root.children.partition { it.id == recycleBinId }
    return others.map { GroupRowModel(it.id, it.name, entryCount(it), false) } +
        bin.map { GroupRowModel(it.id, it.name, null, true) }
}

/** Every entry outside the recycle bin. */
fun allEntries(root: GroupNode, recycleBinId: String?): List<EntrySummary> {
    fun walk(g: GroupNode): List<EntrySummary> =
        if (g.id == recycleBinId) emptyList() else g.entries + g.children.flatMap(::walk)
    return walk(root)
}

fun findGroup(root: GroupNode, id: String): GroupNode? =
    if (root.id == id) root else root.children.firstNotNullOfOrNull { findGroup(it, id) }

/** Entry id to the name of the group that holds it, for the "user · group" line in lists that mix groups. */
fun groupNamesByEntry(root: GroupNode): Map<String, String> {
    val names = HashMap<String, String>()
    fun walk(g: GroupNode) {
        g.entries.forEach { names[it.id] = g.name }
        g.children.forEach(::walk)
    }
    walk(root)
    return names
}
