import SwiftUI
import OxkeyKit

/// Sidebar group and its subgroups. Expansion lives in `expanded`, so the browser can open the
/// path to the selected group.
private struct GroupTree<Menu: View>: View {
    let group: GroupNode
    let recycleBinId: String?
    @Binding var expanded: Set<String>
    let menu: (GroupNode) -> Menu

    var body: some View {
        if group.children.isEmpty {
            label
        } else {
            DisclosureGroup(isExpanded: Binding(
                get: { expanded.contains(group.id) },
                set: { if $0 { expanded.insert(group.id) } else { expanded.remove(group.id) } }
            )) {
                ForEach(group.children, id: \.id) { child in
                    GroupTree(group: child, recycleBinId: recycleBinId, expanded: $expanded, menu: menu)
                }
            } label: {
                label
            }
        }
    }

    private var label: some View {
        GroupLabel(group: group, isRecycleBin: group.id == recycleBinId)
            .tag(group.id)
            .contextMenu { menu(group) }
    }
}

private enum GroupDialog: Identifiable {
    case new(parentId: String)
    case rename(id: String, name: String)

    var id: String {
        switch self {
        case .new(let parentId): "new-\(parentId)"
        case .rename(let id, _): "rename-\(id)"
        }
    }
    var confirmLabel: String {
        switch self {
        case .new: "Create"
        case .rename: "Rename"
        }
    }
    var title: String {
        switch self {
        case .new: "New Group"
        case .rename: "Rename Group"
        }
    }
}

/// Sidebar row: the group's icon, or the trash symbol for the recycle bin.
private struct GroupLabel: View {
    let group: GroupNode
    let isRecycleBin: Bool

    var body: some View {
        Label {
            Text(group.name)
        } icon: {
            if isRecycleBin {
                Image(systemName: "trash")
            } else {
                EntryIconView(icon: group.icon)
            }
        }
    }
}

private struct EntryRow: View {
    let entry: EntrySummary
    /// Set for search results: the group the entry is in, shown after the username.
    var groupName: String?

    var body: some View {
        HStack(spacing: 10) {
            EntryIconView(icon: entry.icon, size: 26, title: entry.title)
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.title).font(.headline).lineLimit(1)
                let detail = [entry.username, groupName ?? ""].filter { !$0.isEmpty }.joined(separator: " \u{00B7} ")
                if !detail.isEmpty {
                    Text(detail).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
                }
            }
        }
        .padding(.vertical, 3)
    }
}

struct BrowserView: View {
    @Environment(VaultSession.self) private var session
    // groupDialog is never cleared, so the alert actions do not depend on the order SwiftUI resets the flag.
    @State private var groupDialog: GroupDialog?
    @State private var showGroupDialog = false
    @State private var groupName = ""
    /// Set only for deletes that are permanent; moving to the recycle bin needs no confirmation.
    @State private var entryToDelete: EntrySummary?
    @State private var groupToDelete: GroupNode?
    @State private var confirmEmptyBin = false
    @State private var showSaved = false
    @State private var expanded: Set<String> = []

    var body: some View {
        @Bindable var session = session
        NavigationSplitView {
            if let root = session.root {
                // no group is highlighted while the list shows search results
                List(selection: Binding(
                    get: { session.isSearching ? nil : session.selectedGroupId },
                    set: { id in
                        // the same group again still leaves the search
                        session.searchText = ""
                        session.selectedGroupId = id
                    }
                )) {
                    GroupTree(group: root, recycleBinId: session.recycleBinId, expanded: $expanded) { group in
                        groupMenu(group, isRoot: group.id == root.id)
                    }
                }
                .navigationSplitViewColumnWidth(min: 160, ideal: 200)
                .onChange(of: session.selectedGroupId, initial: true) {
                    // open the path to the selected group, and the root at least
                    let path = session.selectedGroupId.flatMap { root.path(to: $0)?.dropLast() } ?? []
                    expanded.formUnion([root.id] + path)
                }
            }
        } content: {
            let entries = session.visibleEntries
            let groups = session.isSearching ? groupNames() : [:]
            List(entries, id: \.id, selection: $session.selectedEntryId) { entry in
                EntryRow(entry: entry, groupName: groups[entry.id])
                .contextMenu {
                    Button("Edit…") { session.selectedEntryId = entry.id; session.beginEditSelected() }
                    if showsBinContents {
                        Button("Restore") { attempt { try session.restore(id: entry.id) } }
                    }
                    Button(session.deletesPermanently(id: entry.id) ? "Delete Permanently…" : "Move to Recycle Bin",
                           role: .destructive) { delete(entry) }
                }
            }
            .overlay {
                if entries.isEmpty {
                    if session.isSearching {
                        ContentUnavailableView.search(text: session.searchText)
                    } else {
                        ContentUnavailableView {
                            Label("This Group Is Empty", systemImage: "tray")
                        } actions: {
                            Button("New Entry") { session.beginNewEntry() }
                        }
                    }
                }
            }
            .navigationSplitViewColumnWidth(min: 220, ideal: 280)
        } detail: {
            // Only show an entry that is in the visible list.
            if let id = session.selectedEntryId,
               session.visibleEntries.contains(where: { $0.id == id }),
               let entry = session.entry(id: id) {
                EntryDetailView(entry: entry).id(entry.id)
            } else {
                ContentUnavailableView("No Entry Selected", systemImage: "key",
                                       description: Text("Select an entry to see its fields."))
            }
        }
        .searchable(text: $session.searchText, placement: .toolbar, prompt: "Search")
        .navigationSubtitle(subtitle)
        .overlay(alignment: .bottom) {
            if showSaved {
                Label("Saved", systemImage: "checkmark.circle.fill")
                    .font(.callout.weight(.medium))
                    .padding(.horizontal, 14)
                    .padding(.vertical, 8)
                    .background(.regularMaterial, in: Capsule())
                    .shadow(radius: 4, y: 2)
                    .padding(.bottom, 16)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                    .accessibilityAddTraits(.updatesFrequently)
            }
        }
        .onChange(of: session.lastSaved) {
            guard session.lastSaved != nil else { return }
            withAnimation(.snappy) { showSaved = true }
            let shown = session.lastSaved
            Task {
                try? await Task.sleep(for: .seconds(1.5))
                // a newer save keeps the confirmation up a little longer
                if session.lastSaved == shown { withAnimation(.snappy) { showSaved = false } }
            }
        }
        .navigationTitle(title)
        .toolbar {
            ToolbarItemGroup {
                Button { session.beginNewEntry() } label: { Label("New Entry", systemImage: "plus") }
                    .help("New Entry (⌘N)")
                Button { session.beginEditSelected() } label: { Label("Edit", systemImage: "pencil") }
                    .help("Edit Entry (⌘E)")
                    .disabled(session.selectedEntryId == nil)
                Button {
                    if let entry = session.selectedEntryId.flatMap({ id in session.visibleEntries.first { $0.id == id } }) {
                        delete(entry)
                    }
                } label: { Label("Delete", systemImage: "trash") }
                    .help("Delete Entry")
                    .disabled(session.selectedEntryId == nil)
            }
            ToolbarItemGroup {
                Button { Task { await session.saveRequested() } } label: { Label("Save", systemImage: "square.and.arrow.down") }
                    .help("Save (⌘S)")
                    .disabled(!session.isDirty || session.isSaving)
                Button { session.requestLock() } label: { Label("Lock", systemImage: "lock") }
                    .help("Lock (⌘L)")
                    .disabled(session.isSaving)
            }
        }
        .sheet(item: $session.editor) { EntryEditorView(request: $0) }
        .alert(groupDialog?.title ?? "", isPresented: $showGroupDialog) {
            TextField("Name", text: $groupName)
            Button("Cancel", role: .cancel) {}
            Button(groupDialog?.confirmLabel ?? "OK") { applyGroupDialog() }
        }
        .confirmationDialog(
            "Delete \u{201C}\(entryToDelete?.title ?? "")\u{201D}?",
            isPresented: Binding(get: { entryToDelete != nil }, set: { if !$0 { entryToDelete = nil } }),
            presenting: entryToDelete
        ) { entry in
            Button("Delete Permanently", role: .destructive) { attempt { try session.deleteEntry(id: entry.id) } }
        } message: { _ in
            Text("This cannot be undone.")
        }
        .confirmationDialog(
            "Delete group \u{201C}\(groupToDelete?.name ?? "")\u{201D}?",
            isPresented: Binding(get: { groupToDelete != nil }, set: { if !$0 { groupToDelete = nil } }),
            presenting: groupToDelete
        ) { group in
            Button("Delete Permanently", role: .destructive) { attempt { try session.deleteGroup(id: group.id) } }
        } message: { group in
            let n = group.totalEntryCount
            Text("This also deletes \(n) \(n == 1 ? "entry" : "entries") in it and its subgroups. This cannot be undone.")
        }
        .confirmationDialog("Empty the Recycle Bin?", isPresented: $confirmEmptyBin) {
            Button("Empty Recycle Bin", role: .destructive) { attempt { try session.emptyRecycleBin() } }
        } message: {
            Text("Everything in the Recycle Bin is deleted permanently. This cannot be undone.")
        }
        .frame(minWidth: 820, minHeight: 480)
    }

    private var databaseName: String {
        session.fileURL?.deletingPathExtension().lastPathComponent ?? "Oxkey"
    }

    /// Window title: what the entry list shows.
    private var title: String {
        if session.isSearching { return "Search Results" }
        return session.selectedGroupId.flatMap { session.root?.find($0)?.name } ?? databaseName
    }

    /// Window subtitle: the database, and what happened to the edits.
    private var subtitle: String {
        if session.isSearching {
            let n = session.visibleEntries.count
            return "\(n) \(n == 1 ? "entry" : "entries") in \(databaseName)"
        }
        return [databaseName, saveStatus].filter { !$0.isEmpty }.joined(separator: " \u{00B7} ")
    }

    /// Group name of every entry, for search results.
    private func groupNames() -> [String: String] {
        var names: [String: String] = [:]
        func collect(_ group: GroupNode) {
            for entry in group.entries { names[entry.id] = group.name }
            group.children.forEach(collect)
        }
        session.root.map(collect)
        return names
    }

    /// What happened to the edits.
    private var saveStatus: String {
        if session.isSaving { return "Saving…" }
        if session.isDirty { return "Unsaved changes" }
        if let saved = session.lastSaved { return "Saved \(saved.formatted(date: .omitted, time: .shortened))" }
        return ""
    }

    @ViewBuilder
    private func groupMenu(_ group: GroupNode, isRoot: Bool) -> some View {
        Button("New Group…") { groupName = ""; groupDialog = .new(parentId: group.id); showGroupDialog = true }
        Button("Rename…") { groupName = group.name; groupDialog = .rename(id: group.id, name: group.name); showGroupDialog = true }
        if group.id == session.recycleBinId {
            Divider()
            Button("Empty Recycle Bin…", role: .destructive) { confirmEmptyBin = true }
                .disabled(group.children.isEmpty && group.entries.isEmpty)
        } else if !isRoot {
            if session.isInRecycleBin(groupId: group.id) {
                Button("Restore") { attempt { try session.restore(id: group.id) } }
            }
            Divider()
            let permanent = session.deletesPermanently(id: group.id)
            Button(permanent ? "Delete Permanently…" : "Move to Recycle Bin", role: .destructive) {
                if permanent {
                    groupToDelete = group
                } else {
                    attempt { try session.deleteGroup(id: group.id) }
                }
            }
        }
    }

    /// The entry list shows a group in the recycle bin (search results never come from there).
    private var showsBinContents: Bool {
        !session.isSearching && session.selectedGroupId.map { session.isInRecycleBin(groupId: $0) } == true
    }

    /// Moves to the recycle bin right away; a permanent delete asks first.
    private func delete(_ entry: EntrySummary) {
        if session.deletesPermanently(id: entry.id) {
            entryToDelete = entry
        } else {
            attempt { try session.deleteEntry(id: entry.id) }
        }
    }

    private func applyGroupDialog() {
        let name = groupName.trimmingCharacters(in: .whitespaces)
        guard let dialog = groupDialog, !name.isEmpty else { return }
        attempt {
            switch dialog {
            case .new(let parentId): session.selectedGroupId = try session.createGroup(parentId: parentId, name: name)
            case .rename(let id, _): try session.renameGroup(id: id, name: name)
            }
        }
    }

    private func attempt(_ body: () throws -> Void) {
        do { try body() } catch { session.report(error) }
    }
}
