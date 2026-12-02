import SwiftUI
import OxkeyKit

/// Sidebar group and its subgroups. Expansion lives in `expanded`, so the browser can open the
/// path to the selected group.
private struct GroupTree<Menu: View>: View {
    let group: GroupNode
    let recycleBinId: String?
    /// The sidebar's selection, for the grey highlight.
    let selectedId: String?
    @Binding var expanded: Set<String>
    let menu: (GroupNode) -> Menu
    /// An entry or group id was dropped on the row; true if it was taken.
    let onDrop: ([String], GroupNode) -> Bool
    /// Strength of the tree guide on the left of a subgroup row: 1 at the top of a group's children,
    /// fading towards the last one; 0 for top-level groups, which have none.
    var guide: Double = 0
    /// Strength at the bottom edge of this row, so the rows' segments join into one smooth fade.
    var guideEnd: Double = 0
    /// Nesting level: 0 for top-level groups.
    var depth = 0
    @State private var dropTargeted = false

    var body: some View {
        if group.children.isEmpty {
            label
        } else {
            DisclosureGroup(isExpanded: Binding(
                get: { expanded.contains(group.id) },
                set: { if $0 { expanded.insert(group.id) } else { expanded.remove(group.id) } }
            )) {
                ForEach(Array(group.children.enumerated()), id: \.element.id) { index, child in
                    GroupTree(group: child, recycleBinId: recycleBinId, selectedId: selectedId, expanded: $expanded, menu: menu, onDrop: onDrop,
                              guide: Self.fade(index, of: group.children.count),
                              guideEnd: Self.fade(index + 1, of: group.children.count), depth: depth + 1)
                }
            } label: {
                label
            }
        }
    }

    private static func fade(_ index: Int, of count: Int) -> Double { 1 - 0.8 * Double(index) / Double(max(count, 1)) }

    private var label: some View {
        let isRecycleBin = group.id == recycleBinId
        return GroupLabel(group: group, isRecycleBin: isRecycleBin, nested: guide > 0)
            .padding(.leading, guide > 0 ? 12 : 0) // air between the tree guide and a subgroup's icon
            .sidebarRow(selected: selectedId == group.id, count: isRecycleBin ? nil : group.totalEntryCount,
                        guide: depth > 0 ? .init(from: guide, to: guideEnd, depth: depth) : nil)
            .tag(group.id)
            .contextMenu { menu(group) }
            .overlay { if dropTargeted { RoundedRectangle(cornerRadius: 6).stroke(Color.accentColor, lineWidth: 2) } }
            .dropDestination(for: String.self) { ids, _ in onDrop(ids, group) } isTargeted: { dropTargeted = $0 }
            .modifier(DraggableUnless(isFixed: isRecycleBin, id: group.id))
    }
}

/// Groups can be dragged to another group, except the recycle bin.
private struct DraggableUnless: ViewModifier {
    let isFixed: Bool
    let id: String

    func body(content: Content) -> some View {
        if isFixed { content } else { content.draggable(id) }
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

/// Sidebar row: a symbol picked from the name for KeePass's folder icons, the group's own icon
/// otherwise (built-in ones tinted by name), or the grey trash symbol for the recycle bin.
private struct GroupLabel: View {
    let group: GroupNode
    let isRecycleBin: Bool
    /// Subgroups stay neutral grey, so only the top level carries colour.
    let nested: Bool

    var body: some View {
        Label {
            Text(group.name)
        } icon: {
            if isRecycleBin {
                Image(systemName: "trash").foregroundStyle(.secondary)
            } else if GroupStyle.isFolder(group.icon) {
                let symbol = GroupStyle.symbol(forName: group.name)
                Image(systemName: symbol)
                    .foregroundStyle(nested ? Color(nsColor: .secondaryLabelColor)
                                     : symbol == "folder" ? HorizonBackground.glow : GroupStyle.color(forName: group.name))
            } else if case .custom = group.icon {
                EntryIconView(icon: group.icon)
            } else {
                EntryIconView(icon: group.icon).foregroundStyle(GroupStyle.color(forName: group.name))
            }
        }
    }
}

/// Selected row: a soft ember pill with a fine rim. Shared by the sidebar and the entry list.
private struct EmberPill: View {
    var body: some View {
        RoundedRectangle(cornerRadius: 10)
            .fill(HorizonBackground.glow.opacity(0.16))
            .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(HorizonBackground.glow.opacity(0.22)))
            .padding(.horizontal, 10)
    }
}

/// The tree guide of one subgroup row: strength at its top and bottom edge, and its nesting level.
private struct TreeGuide {
    let from: Double
    let to: Double
    let depth: Int
}

/// A sidebar row's background: the ember pill when selected, plus the tree guide. It is the
/// row's background, not its content's, so it fills the whole row and the guide has no gaps.
private struct SidebarRowBackground: View {
    let selected: Bool
    let guide: TreeGuide?

    var body: some View {
        ZStack(alignment: .leading) {
            if selected { EmberPill() }
            if let guide {
                LinearGradient(colors: [HorizonBackground.glow.opacity(0.30 * guide.from),
                                        HorizonBackground.glow.opacity(0.30 * guide.to)],
                               startPoint: .top, endPoint: .bottom)
                    .frame(width: 1)
                    // measured from the pill's edge: under the parent's icon, one step further in per level
                    .padding(.leading, 10 + 27 + 12.5 * Double(guide.depth - 1))
            }
        }
        // without this the row sizes the background to its content and centres it
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    }
}

private extension ToolbarContent {
    /// macOS 26 wraps toolbar items in a glass capsule; the vault look wants bare icons on the window.
    @ToolbarContentBuilder func bare() -> some ToolbarContent {
        if #available(macOS 26.0, *) {
            sharedBackgroundVisibility(.hidden)
        } else {
            self
        }
    }
}

private extension View {
    /// Lets the idle screen put the cursor in the toolbar search field (macOS 15+; older: no-op).
    @ViewBuilder func focusSearch(_ focus: FocusState<Bool>.Binding) -> some View {
        if #available(macOS 15.0, *) {
            searchFocused(focus)
        } else {
            self
        }
    }

    /// No soft scroll-edge band under the toolbar: the window background shows through it.
    @ViewBuilder func flatToolbar() -> some View {
        if #available(macOS 26.0, *) {
            scrollEdgeEffectHidden(true, for: .top)
        } else {
            self
        }
    }

    /// Rows scrolled under the see-through toolbar fade out instead of running into the window title.
    /// Kept out of `BrowserView.body`: the modifier chain there is at the type-checker's limit.
    func fadeUnderToolbar() -> some View {
        let fade: LinearGradient = LinearGradient(colors: [.clear, .clear, .black], startPoint: .top, endPoint: .bottom)
        return mask {
            VStack(spacing: 0) {
                fade.frame(height: 56)
                Color.black
            }
            .ignoresSafeArea()
        }
    }

    /// Sidebar row look: a soft ember pill, focused or not, instead of the system highlight; the
    /// label keeps its colours when selected; an optional right-aligned count.
    func sidebarRow(selected: Bool, count: Int?, guide: TreeGuide? = nil) -> some View {
        environment(\.backgroundProminence, .standard)
            .badge(count.map { Text("\($0)").monospacedDigit().foregroundStyle(selected ? HorizonBackground.glow : Color(nsColor: .secondaryLabelColor)) })
            .listRowBackground(SidebarRowBackground(selected: selected, guide: guide))
    }
}

/// While the sidebar has focus, its AppKit outline view draws the accent selection over
/// `sidebarRow`'s grey background. This turns that highlight off, so the row stays grey either
/// way; selection and keyboard navigation are unaffected. Placed as the List's background, it
/// looks for the nearest table view around it.
private struct NoNativeSelectionHighlight: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView { NSView() }

    func updateNSView(_ view: NSView, context: Context) {
        // the outline view is not in the hierarchy yet while SwiftUI builds it
        DispatchQueue.main.async {
            var ancestor = view.superview
            while let current = ancestor {
                if let table = Self.table(in: current) {
                    table.selectionHighlightStyle = .none
                    return
                }
                ancestor = current.superview
            }
        }
    }

    private static func table(in view: NSView) -> NSTableView? {
        if let table = view as? NSTableView { return table }
        return view.subviews.lazy.compactMap(table(in:)).first
    }
}

/// macOS 26 draws the sidebar as a floating glass pane with hard edges. This moves the sidebar
/// content out of the glass view, hides the glass and the divider, shadow and toolbar background
/// views, so the window background runs through all three columns. AppKit builds the toolbar
/// background late and rebuilds parts of the split view on layout changes, so the pass repeats
/// after window updates (at most every 0.25 s); the divider rects still resize the columns while
/// their views are hidden.
private struct FlatSidebar: NSViewRepresentable {
    @MainActor final class Coordinator {
        nonisolated(unsafe) var observer: NSObjectProtocol?
        var pending = false

        deinit { observer.map(NotificationCenter.default.removeObserver) }

        func schedule(_ window: NSWindow) {
            guard !pending else { return }
            pending = true
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self, weak window] in
                self?.pending = false
                if let root = window?.contentView?.superview{ FlatSidebar.flatten(root) }
            }
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator() }
    func makeNSView(context: Context) -> NSView { NSView() }

    func updateNSView(_ view: NSView, context: Context) {
        let coordinator = context.coordinator
        DispatchQueue.main.async { [weak view] in
            guard let window = view?.window else { return }
            // the sidebar has to leave the glass before its first layout, or its counts sit too far left
            if let root = window.contentView?.superview { FlatSidebar.flatten(root) }
            coordinator.schedule(window)
            guard coordinator.observer == nil else { return }
            // The sidebar's scroll pocket paints a grey block until the first resize of the split view
            // (the first layout is 1 pt too large). Do that resize once, by 1 pt and back.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { [weak window] in
                guard let split = window?.contentView?.superview.flatMap(FlatSidebar.splitView(in:)),
                      let sidebar = split.arrangedSubviews.first else { return }
                let width = sidebar.frame.width
                split.setPosition(width + 1, ofDividerAt: 0)
                DispatchQueue.main.async { split.setPosition(width, ofDividerAt: 0) }
            }
            coordinator.observer = NotificationCenter.default.addObserver(
                forName: NSWindow.didUpdateNotification, object: window, queue: .main
            ) { [weak coordinator, weak window] _ in
                MainActor.assumeIsolated {
                    if let coordinator, let window { coordinator.schedule(window) }
                }
            }
        }
    }

    fileprivate static func splitView(in view: NSView) -> NSSplitView? {
        if let split = view as? NSSplitView, split.arrangedSubviews.count >= 3 { return split }
        return view.subviews.lazy.compactMap(splitView(in:)).first
    }

    fileprivate static func flatten(_ view: NSView) {
        // take the sidebar content out of the glass pane and hide the pane
        if #available(macOS 26.0, *), let glass = view as? NSGlassEffectView,
           let content = glass.contentView, let wrapper = glass.superview,
           String(describing: type(of: wrapper)) == "_NSSplitViewItemViewWrapper" {
            glass.contentView = nil
            content.translatesAutoresizingMaskIntoConstraints = false
            wrapper.addSubview(content)
            NSLayoutConstraint.activate([
                content.leadingAnchor.constraint(equalTo: wrapper.leadingAnchor),
                content.trailingAnchor.constraint(equalTo: wrapper.trailingAnchor),
                content.topAnchor.constraint(equalTo: wrapper.topAnchor),
                content.bottomAnchor.constraint(equalTo: wrapper.bottomAnchor),
            ])
            glass.isHidden = true
            return
        }
        let name = String(describing: type(of: view))
        if ["NSSplitDividerView", "_NSSplitViewShadowView", "NSTitlebarBackgroundView"].contains(name) {
            view.isHidden = true
        }
        view.subviews.forEach(flatten)
    }
}

private struct EntryRow: View {
    let entry: EntrySummary
    /// Set for search results and All Entries: the group the entry is in, shown after the username.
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

/// Detail pane while no entry is selected: the app icon, the database and its quick actions.
private struct IdleView: View {
    @Environment(VaultSession.self) private var session
    @Environment(\.openWindow) private var openWindow
    let onNewGroup: () -> Void
    let onSearch: () -> Void

    private var globalShortcut: String? {
        session.defaults.bool(forKey: Preferences.quickSearch) ? Shortcut.stored(in: session.defaults).label : nil
    }

    var body: some View {
        VStack(spacing: 0) {
            OxkeyMark().frame(width: 88, height: 88).accessibilityHidden(true)
            Text("Oxkey").font(.system(size: 30, weight: .bold)).padding(.top, 12)
            Text(session.fileURL?.deletingPathExtension().lastPathComponent ?? "")
                .font(.system(size: 15, weight: .medium)).foregroundStyle(.secondary)
                .lineLimit(1).truncationMode(.middle).padding(.top, 6)
            let n = session.allEntries.count
            Text("\(n) \(n == 1 ? "entry" : "entries")").font(.subheadline).foregroundStyle(.tertiary).padding(.top, 1)

            VStack(spacing: 2) {
                row("New Entry", "plus", "\u{2318}N") { session.beginNewEntry() }
                row("New Group", "folder.badge.plus", nil, onNewGroup)
                row("Search", "magnifyingglass", "\u{2318}F", onSearch)
                row("Password Generator", "dice", nil) { openWindow(id: "generator") }
                row("Lock", "lock", "\u{2318}L") { session.requestLock() }
            }
            .frame(width: 280).padding(.top, 28)

            if let globalShortcut {
                Text("\(globalShortcut) searches from any app")
                    .font(.footnote).foregroundStyle(.tertiary).padding(.top, 16)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func row(_ title: String, _ symbol: String, _ key: String?, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: symbol).foregroundStyle(HorizonBackground.glow).frame(width: 20)
                Text(title)
                Spacer()
                if let key { Text(key).font(.callout.monospaced()).foregroundStyle(.tertiary) }
            }
            .padding(.horizontal, 12).padding(.vertical, 7)
            .contentShape(Rectangle())
        }
        .buttonStyle(IdleRowStyle())
    }
}

/// The Oxkey mark without the app-icon plate: a vault-door disc with the keyhole punched out, on
/// the same 100-unit grid as `scripts/make-app-icon.swift` (y flipped: SwiftUI's y points down).
private struct OxkeyMark: View {
    var body: some View {
        Canvas { ctx, size in
            let k = size.width / 100
            func p(_ x: Double, _ y: Double) -> CGPoint { CGPoint(x: x * k, y: y * k) }
            let drop = (81.0 - 16.0).squareRoot()
            var mark = Path(ellipseIn: CGRect(x: 20 * k, y: 20 * k, width: 60 * k, height: 60 * k))
            // keyhole as one outline: head (r 9, centre y 42) over the top into the widening stem
            mark.move(to: p(46, 42 + drop))
            mark.addArc(center: p(50, 42), radius: 9 * k, startAngle: .radians(atan2(drop, -4)),
                        endAngle: .radians(atan2(drop, 4)), clockwise: false)
            mark.addLine(to: p(56.5, 67)); mark.addLine(to: p(43.5, 67)); mark.closeSubpath()
            ctx.fill(mark, with: .color(HorizonBackground.glow), style: FillStyle(eoFill: true))
        }
    }
}

private struct IdleRowStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(Color.white.opacity(configuration.isPressed ? 0.10 : 0), in: RoundedRectangle(cornerRadius: 8))
            .background { HoverFill() }
    }

    private struct HoverFill: View {
        @State private var hovering = false
        var body: some View {
            RoundedRectangle(cornerRadius: 8).fill(Color.white.opacity(hovering ? 0.06 : 0))
                .onHover { hovering = $0 }
        }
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
    /// The group whose icon the "Change Icon…" sheet is choosing.
    @State private var iconGroup: GroupNode?
    @State private var showSaved = false
    @FocusState private var searchFocused: Bool
    @State private var expanded: Set<String> = []
    /// A drag hovers over the root's header.
    @State private var rootDropTargeted = false

    /// Drop of a dragged entry or group on a sidebar group. On the recycle bin it deletes (entries only).
    private func drop(_ ids: [String], onto group: GroupNode) -> Bool {
        guard let id = ids.first, session.entry(id: id) != nil || session.root?.find(id) != nil else { return false }
        if group.id == session.recycleBinId {
            guard session.entry(id: id) != nil, !session.deletesPermanently(id: id) else { return false }
            attempt { try session.deleteEntry(id: id) }
        } else {
            attempt { try session.moveToGroup(id: id, groupId: group.id) }
        }
        return true
    }

    // Kept out of `body` with explicit types: inline, the two filters plus `+` made the type-checker
    // of Xcode 26.6 give up on the CI runner while Xcode 27 on a faster Mac still managed.
    private func groupsBinLast(_ root: GroupNode) -> [GroupNode] {
        let binId: String? = session.recycleBinId
        let others: [GroupNode] = root.children.filter { $0.id != binId }
        let bin: [GroupNode] = root.children.filter { $0.id == binId }
        return others + bin
    }

    @ViewBuilder private var sidebar: some View {
        if let root = session.root {
            // no group is highlighted while the list shows search results
            let selectedId = session.isSearching ? nil : session.selectedGroupId
            List(selection: Binding(
                get: { selectedId },
                set: { id in
                    // the same group again still leaves the search
                    session.searchText = ""
                    session.selectedGroupId = id
                }
            )) {
                Label {
                    Text("All Entries")
                } icon: {
                    Image(systemName: "square.stack").foregroundStyle(Color.accentColor)
                }
                .sidebarRow(selected: selectedId == VaultSession.allEntriesId, count: session.allEntries.count)
                .tag(VaultSession.allEntriesId)
                ForEach(VaultSession.Section.allCases, id: \.rawValue) { section in
                    let count = session.allEntries.filter(section.contains).count
                    if count > 0 {
                        Label {
                            Text(section.title)
                        } icon: {
                            Image(systemName: section.symbol).foregroundStyle(Color.accentColor)
                        }
                        .sidebarRow(selected: selectedId == section.rawValue, count: count)
                        .tag(section.rawValue)
                    }
                }
                // the root is not a row: its name heads its children
                Section {
                    // the recycle bin closes the list
                    ForEach(groupsBinLast(root), id: \.id) { group in
                        GroupTree(group: group, recycleBinId: session.recycleBinId, selectedId: selectedId,
                                  expanded: $expanded, menu: { groupMenu($0, isRoot: false) }, onDrop: drop)
                    }
                } header: {
                    Text(root.name)
                        .font(.system(size: 12.5, weight: .semibold))
                        .foregroundStyle(.secondary)
                        .textCase(nil)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                        .contextMenu { groupMenu(root, isRoot: true) }
                        .padding(.vertical, 4)
                        .dropDestination(for: String.self) { ids, _ in drop(ids, onto: root) } isTargeted: { rootDropTargeted = $0 }
                        .overlay { if rootDropTargeted { RoundedRectangle(cornerRadius: 6).stroke(Color.accentColor, lineWidth: 2) } }
                }
            }
            .background(NoNativeSelectionHighlight())
            .scrollContentBackground(.hidden)
            .flatToolbar()
            .toolbar(removing: .sidebarToggle)
            .navigationSplitViewColumnWidth(min: 160, ideal: 200)
            .onChange(of: session.selectedGroupId, initial: true) {
                // open the path to the selected group
                let path = session.selectedGroupId.flatMap { root.path(to: $0)?.dropLast() } ?? []
                expanded.formUnion(path)
            }
        }
    }

    @ViewBuilder private var entryList: some View {
        @Bindable var session = session
        let entries = session.visibleEntries
        let groups = session.isSearching || session.showsAllEntries ? groupNames() : [:]
        List(entries, id: \.id, selection: $session.selectedEntryId) { entry in
            EntryRow(entry: entry, groupName: groups[entry.id])
            .draggable(entry.id)
            .environment(\.backgroundProminence, .standard)
            .listRowBackground(session.selectedEntryId == entry.id ? EmberPill() : nil)
            .contextMenu {
                Button("Edit…") { session.selectedEntryId = entry.id; session.beginEditSelected() }
                if showsBinContents {
                    Button("Restore") { attempt { try session.restore(id: entry.id) } }
                }
                Divider()
                Button("Download Website Icons…") { session.iconOffer = .database }
                    .disabled(session.iconProgress != nil)
                Divider()
                Button(session.deletesPermanently(id: entry.id) ? "Delete Permanently…" : "Move to Recycle Bin",
                       role: .destructive) { delete(entry) }
            }
        }
        .background(NoNativeSelectionHighlight())
        .scrollContentBackground(.hidden)
        .flatToolbar()
        .fadeUnderToolbar()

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
        .overlay(alignment: .trailing) {
            // a hairline between list and detail that fades out at both ends
            LinearGradient(colors: [.clear, .white.opacity(0.10), .white.opacity(0.10), .clear],
                           startPoint: .top, endPoint: .bottom)
                .frame(width: 1)
                .allowsHitTesting(false)
        }
        .navigationSplitViewColumnWidth(min: 220, ideal: 280)
    }

    @ViewBuilder private var detailPane: some View {
        // Only show an entry that is in the visible list.
        if let id = session.selectedEntryId,
           session.visibleEntries.contains(where: { $0.id == id }),
           let entry = session.entry(id: id) {
            EntryDetailView(entry: entry).id(entry.id).flatToolbar()
        } else {
            IdleView(onNewGroup: {
                groupName = ""
                groupDialog = .new(parentId: session.root?.id ?? "")
                showGroupDialog = true
            }, onSearch: { searchFocused = true })
        }
    }

    @ViewBuilder private var split: some View {
        @Bindable var session = session
        NavigationSplitView {
            sidebar
        } content: {
            entryList
        } detail: {
            detailPane
        }
        .background(FlatSidebar())
        .searchable(text: $session.searchText, placement: .toolbar, prompt: "Search")
        .focusSearch($searchFocused)
        // Esc leaves the entry and shows the idle screen; a shortcut sees the key before the list's table
        .background {
            Button("") { session.selectedEntryId = nil }
                .keyboardShortcut(.escape, modifiers: [])
                .disabled(session.selectedEntryId == nil)
                .opacity(0)
                .accessibilityHidden(true)
        }
    }

    var body: some View {
        @Bindable var session = session
        split
        .navigationSubtitle(subtitle)
        .overlay(alignment: .bottom) { savedToast }
        .onChange(of: session.lastSaved) { flashSaved() }
        .navigationTitle(title)
        // the design has no sidebar button; the glass square it gets on macOS 26 does not fit the vault look
        .toolbar(removing: .sidebarToggle)
        .toolbar {
            if let progress = session.iconProgress {
                ToolbarItemGroup {
                    ProgressView(value: Double(progress.done), total: Double(max(progress.total, 1)))
                        .frame(width: 80)
                    Text("Icons \(progress.done)/\(progress.total)")
                        .monospacedDigit()
                    Button { session.cancelIconDownload() } label: { Label("Stop", systemImage: "xmark.circle") }
                        .help("Stop Downloading Icons")
                }
                .bare()
            }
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
            .bare()
            ToolbarItemGroup {
                Button { Task { await session.saveRequested() } } label: { Label("Save", systemImage: "square.and.arrow.down") }
                    .help("Save (⌘S)")
                    .disabled(!session.isDirty || session.isSaving)
                Button { session.requestLock() } label: { Label("Lock", systemImage: "lock") }
                    .help("Lock (⌘L)")
                    .disabled(session.isSaving)
            }
            .bare()
        }
        .sheet(item: $session.editor) { EntryEditorView(request: $0).sheetAppearance() }
        .sheet(isPresented: $session.showsAudit) { AuditView().sheetAppearance() }
        .sheet(isPresented: $session.showsSSHKeys) { SSHKeysView().sheetAppearance() }
        .sheet(item: $session.addingSSHKey) { AddSSHKeyView(request: $0).sheetAppearance() }
        .sheet(isPresented: $session.showsCredentials) { CredentialsView().sheetAppearance() }
        .sheet(isPresented: $session.showsEncryption) { EncryptionView().sheetAppearance() }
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
        .sheet(isPresented: Binding(get: { iconGroup != nil }, set: { if !$0 { iconGroup = nil } })) {
            if let group = iconGroup {
                VStack(alignment: .trailing, spacing: 0) {
                    IconPickerView(current: group.icon, url: "", allowsImages: false) { choice in
                        if case .builtin(let index) = choice {
                            attempt { try session.setGroupIcon(groupId: group.id, icon: .builtin(index: index)) }
                        }
                        iconGroup = nil
                    }
                    Button("Cancel", role: .cancel) { iconGroup = nil }
                        .keyboardShortcut(.cancelAction)
                        .padding([.horizontal, .bottom], 14)
                }
                .sheetAppearance()
            }
        }
        .confirmationDialog("Empty the Recycle Bin?", isPresented: $confirmEmptyBin) {
            Button("Empty Recycle Bin", role: .destructive) { attempt { try session.emptyRecycleBin() } }
        } message: {
            Text("Everything in the Recycle Bin is deleted permanently. This cannot be undone.")
        }
        .frame(minWidth: 820, minHeight: 480)
        // the horizon look comes from behind (OxkeyApp), dark in light mode too; WindowGuard
        // darkens the window
        .environment(\.colorScheme, .dark)
    }

    private var databaseName: String {
        session.fileURL?.deletingPathExtension().lastPathComponent ?? "Oxkey"
    }

    /// Window title: what the entry list shows.
    private var title: String {
        if session.isSearching { return "Search Results" }
        if let section = session.selectedGroupId.flatMap(VaultSession.Section.init(rawValue:)) { return section.title }
        if session.showsAllEntries { return "All Entries" }
        return session.selectedGroupId.flatMap { session.root?.find($0)?.name } ?? databaseName
    }

    /// Window subtitle: the database, and what happened to the edits.
    // The toast and its timer live outside `body`: the long modifier chain there is already near
    // the type-checker's limit (Xcode 26 gives up with "unable to type-check in reasonable time").
    @ViewBuilder private var savedToast: some View {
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

    private func flashSaved() {
        guard session.lastSaved != nil else { return }
        withAnimation(.snappy) { showSaved = true }
        let shown = session.lastSaved
        Task {
            try? await Task.sleep(for: .seconds(1.5))
            // a newer save keeps the confirmation up a little longer
            if session.lastSaved == shown { withAnimation(.snappy) { showSaved = false } }
        }
    }

    private var subtitle: String {
        if session.isSearching {
            let n = session.visibleEntries.count
            return "\(n) \(n == 1 ? "entry" : "entries") in \(databaseName)"
        }
        return [databaseName, saveStatus].filter { !$0.isEmpty }.joined(separator: " \u{00B7} ")
    }

    /// Group name of every entry, for search results and All Entries.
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
        // the root has no row to show an icon on
        if !isRoot && group.id != session.recycleBinId {
            Button("Change Icon…") { iconGroup = group }
        }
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
