import SwiftUI
import WeakboxKit

private extension GroupNode {
    var outlineChildren: [GroupNode]? { children.isEmpty ? nil : children }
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

struct BrowserView: View {
    @Environment(VaultSession.self) private var session
    // groupDialog is never cleared, so the alert actions do not depend on the order SwiftUI resets the flag.
    @State private var groupDialog: GroupDialog?
    @State private var showGroupDialog = false
    @State private var groupName = ""
    @State private var entryToDelete: EntrySummary?
    @State private var groupToDelete: GroupNode?

    var body: some View {
        @Bindable var session = session
        NavigationSplitView {
            if let root = session.root {
                List(selection: $session.selectedGroupId) {
                    OutlineGroup([root], id: \.id, children: \.outlineChildren) { group in
                        Label(group.name, systemImage: "folder")
                            .tag(group.id)
                            .contextMenu { groupMenu(group, isRoot: group.id == root.id) }
                    }
                }
                .navigationSplitViewColumnWidth(min: 160, ideal: 200)
            }
        } content: {
            let entries = session.visibleEntries
            List(entries, id: \.id, selection: $session.selectedEntryId) { entry in
                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.title).font(.headline)
                    if !entry.username.isEmpty {
                        Text(entry.username).font(.subheadline).foregroundStyle(.secondary)
                    }
                }
                .padding(.vertical, 3)
                .contextMenu {
                    Button("Edit…") { session.selectedEntryId = entry.id; session.beginEditSelected() }
                    Button("Delete…", role: .destructive) { entryToDelete = entry }
                }
            }
            .overlay {
                if entries.isEmpty {
                    if session.isSearching {
                        ContentUnavailableView.search(text: session.searchText)
                    } else {
                        ContentUnavailableView("No Entries", systemImage: "tray")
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
                ContentUnavailableView("Select an Entry", systemImage: "key")
            }
        }
        .searchable(text: $session.searchText, placement: .toolbar, prompt: "Search")
        .navigationTitle(session.fileURL?.deletingPathExtension().lastPathComponent ?? "Weakbox")
        .toolbar {
            ToolbarItemGroup {
                Button { session.beginNewEntry() } label: { Label("New Entry", systemImage: "plus") }
                    .help("New Entry (⌘N)")
                Button { session.beginEditSelected() } label: { Label("Edit", systemImage: "pencil") }
                    .help("Edit Entry (⌘E)")
                    .disabled(session.selectedEntryId == nil)
                Button {
                    entryToDelete = session.selectedEntryId.flatMap { id in session.visibleEntries.first { $0.id == id } }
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
            Button("Delete Entry", role: .destructive) { attempt { try session.deleteEntry(id: entry.id) } }
        } message: { _ in
            Text("This cannot be undone.")
        }
        .confirmationDialog(
            "Delete group \u{201C}\(groupToDelete?.name ?? "")\u{201D}?",
            isPresented: Binding(get: { groupToDelete != nil }, set: { if !$0 { groupToDelete = nil } }),
            presenting: groupToDelete
        ) { group in
            Button("Delete Group", role: .destructive) { attempt { try session.deleteGroup(id: group.id) } }
        } message: { group in
            let n = group.totalEntryCount
            Text("This also deletes \(n) \(n == 1 ? "entry" : "entries") in it and its subgroups.")
        }
        .frame(minWidth: 820, minHeight: 480)
    }

    @ViewBuilder
    private func groupMenu(_ group: GroupNode, isRoot: Bool) -> some View {
        Button("New Group…") { groupName = ""; groupDialog = .new(parentId: group.id); showGroupDialog = true }
        Button("Rename…") { groupName = group.name; groupDialog = .rename(id: group.id, name: group.name); showGroupDialog = true }
        if !isRoot {
            Divider()
            Button("Delete…", role: .destructive) { groupToDelete = group }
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
