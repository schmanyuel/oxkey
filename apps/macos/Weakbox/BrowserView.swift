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

    var body: some View {
        HStack(spacing: 8) {
            EntryIconView(icon: entry.icon, size: 22)
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.title).font(.headline)
                if !entry.username.isEmpty {
                    Text(entry.username).font(.subheadline).foregroundStyle(.secondary)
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

    var body: some View {
        @Bindable var session = session
        NavigationSplitView {
            if let root = session.root {
                List(selection: $session.selectedGroupId) {
                    OutlineGroup([root], id: \.id, children: \.outlineChildren) { group in
                        GroupLabel(group: group, isRecycleBin: group.id == session.recycleBinId)
                            .tag(group.id)
                            .contextMenu { groupMenu(group, isRoot: group.id == root.id) }
                    }
                }
                .navigationSplitViewColumnWidth(min: 160, ideal: 200)
            }
        } content: {
            let entries = session.visibleEntries
            List(entries, id: \.id, selection: $session.selectedEntryId) { entry in
                EntryRow(entry: entry)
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
        .navigationSubtitle(saveStatus)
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
        .navigationTitle(session.fileURL?.deletingPathExtension().lastPathComponent ?? "Weakbox")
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

    /// Window subtitle: what happened to the edits.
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
