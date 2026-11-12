package dev.oxkey.ui

import uniffi.oxkey_core.EntrySummary
import uniffi.oxkey_core.EntryIcon
import uniffi.oxkey_core.GroupNode

/** One row of the top-level list. [count] is null for the recycle bin. */
data class GroupRowModel(
    val id: String,
    val name: String,
    val count: Int?,
    val isRecycleBin: Boolean,
    val icon: EntryIcon = EntryIcon.Builtin(48u),
)

/** Entries in [group] and all its subgroups. */
fun entryCount(group: GroupNode): Int = group.entries.size + group.children.sumOf(::entryCount)

/** The root's subgroups, with the recycle bin last. Entries directly in the root show under All Entries. */
fun topLevelGroups(root: GroupNode, recycleBinId: String?): List<GroupRowModel> {
    val (bin, others) = root.children.partition { it.id == recycleBinId }
    return others.map { GroupRowModel(it.id, it.name, entryCount(it), false, it.icon) } +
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

/** The group that holds the group [id], or null for the root or an unknown id. */
fun parentOf(root: GroupNode, id: String): GroupNode? =
    if (root.children.any { it.id == id }) root else root.children.firstNotNullOfOrNull { parentOf(it, id) }

/** The ids of the groups from below the root down to [id] (empty for the root itself), or null if there is no such group. */
fun groupPath(root: GroupNode, id: String): List<String>? {
    if (root.id == id) return emptyList()
    for (child in root.children) groupPath(child, id)?.let { return listOf(child.id) + it }
    return null
}

/** A group that another group can be moved into; [depth] indents it (0 is the top level, the root). */
data class MoveTarget(val id: String, val name: String, val depth: Int)

/**
 * Where the group [id] can go: every group in tree order except the recycle bin, the group itself with its
 * subgroups (a group cannot move into itself) and its current parent (nothing would change).
 */
fun moveTargets(root: GroupNode, id: String, recycleBinId: String?): List<MoveTarget> {
    val parentId = parentOf(root, id)?.id
    val targets = ArrayList<MoveTarget>()
    fun walk(g: GroupNode, depth: Int) {
        if (g.id == id || g.id == recycleBinId) return
        if (g.id != parentId) targets += MoveTarget(g.id, g.name, depth)
        g.children.forEach { walk(it, depth + 1) }
    }
    walk(root, 0)
    return targets
}
