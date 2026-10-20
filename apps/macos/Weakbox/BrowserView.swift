import SwiftUI
import WeakboxKit

private extension GroupNode {
    var outlineChildren: [GroupNode]? { children.isEmpty ? nil : children }

    func find(_ groupId: String) -> GroupNode? {
        if id == groupId { return self }
        for child in children {
            if let hit = child.find(groupId) { return hit }
        }
        return nil
    }
}

struct BrowserView: View {
    @Environment(VaultSession.self) private var session

    var body: some View {
        @Bindable var session = session
        NavigationSplitView {
            if let root = session.root {
                List(selection: $session.selectedGroupId) {
                    OutlineGroup([root], id: \.id, children: \.outlineChildren) { group in
                        Label(group.name, systemImage: "folder").tag(group.id)
                    }
                }
                .navigationSplitViewColumnWidth(min: 160, ideal: 200)
            }
        } content: {
            let entries = session.selectedGroupId.flatMap { session.root?.find($0) }?.entries ?? []
            List(entries, id: \.id, selection: $session.selectedEntryId) { entry in
                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.title).font(.headline)
                    if !entry.username.isEmpty {
                        Text(entry.username).font(.subheadline).foregroundStyle(.secondary)
                    }
                }
                .padding(.vertical, 3)
            }
            .overlay {
                if entries.isEmpty {
                    ContentUnavailableView("No Entries", systemImage: "tray")
                }
            }
            .navigationSplitViewColumnWidth(min: 220, ideal: 280)
        } detail: {
            if let id = session.selectedEntryId, let entry = session.entry(id: id) {
                EntryDetailView(entry: entry).id(entry.id)
            } else {
                ContentUnavailableView("Select an Entry", systemImage: "key")
            }
        }
        .navigationTitle(session.fileURL?.deletingPathExtension().lastPathComponent ?? "Weakbox")
        .toolbar {
            ToolbarItem {
                Button { session.lock() } label: { Label("Lock", systemImage: "lock") }
                    .help("Lock (⌘L)")
            }
        }
        .frame(minWidth: 820, minHeight: 480)
    }
}
