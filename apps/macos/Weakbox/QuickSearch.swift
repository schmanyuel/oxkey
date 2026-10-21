import AppKit
import Carbon.HIToolbox
import Observation
import SwiftUI
import WeakboxKit

/// ⇧⌘Space from any app: a floating search panel that copies a field of an entry and closes again.
/// The panel does not activate Weakbox, so the previous app stays in front for pasting.
@MainActor
@Observable
final class QuickSearch: NSObject, NSWindowDelegate {
    static let shortcutLabel = "\u{21E7}\u{2318}Space"

    /// The shortcut is on but another app (or macOS) already uses it.
    private(set) var shortcutTaken = false
    /// Opens (or brings back) the main window; set by a view that has `openWindow`.
    @ObservationIgnored var openMainWindow: (() -> Void)?

    @ObservationIgnored private let session: VaultSession
    @ObservationIgnored private var panel: NSPanel?
    @ObservationIgnored private var hotKey: EventHotKeyRef?
    @ObservationIgnored private var handler: EventHandlerRef?
    @ObservationIgnored private var defaultsObserver: NSObjectProtocol?

    init(session: VaultSession) {
        self.session = session
        super.init()
        updateHotKey()
        defaultsObserver = NotificationCenter.default.addObserver(
            forName: UserDefaults.didChangeNotification, object: session.defaults, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.updateHotKey() }
        }
    }

    // MARK: Hot key

    /// Registers or unregisters ⇧⌘Space to match the setting.
    private func updateHotKey() {
        let wanted = session.defaults.bool(forKey: Preferences.quickSearch)
        guard wanted != (hotKey != nil || shortcutTaken) else { return }
        if let hotKey { UnregisterEventHotKey(hotKey) }
        hotKey = nil
        shortcutTaken = false
        guard wanted else { return }
        installHandler()
        var ref: EventHotKeyRef?
        let id = EventHotKeyID(signature: OSType(0x5745_4B42), id: 1) // "WEKB"
        let status = RegisterEventHotKey(
            UInt32(kVK_Space), UInt32(cmdKey | shiftKey), id, GetApplicationEventTarget(), 0, &ref
        )
        if status == noErr { hotKey = ref } else { shortcutTaken = true }
    }

    private func installHandler() {
        guard handler == nil else { return }
        var spec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        // Carbon calls this on the main thread
        InstallEventHandler(GetApplicationEventTarget(), { _, _, context in
            MainActor.assumeIsolated {
                let quickSearch = Unmanaged<QuickSearch>.fromOpaque(context!).takeUnretainedValue()
                Task { await quickSearch.toggle() }
            }
            return noErr
        }, 1, &spec, Unmanaged.passUnretained(self).toOpaque(), &handler)
    }

    // MARK: Panel

    /// Shows the panel, or closes it when it is already open. A locked database is unlocked with
    /// Touch ID first; without Touch ID the main window comes up for the password.
    func toggle() async {
        if panel?.isVisible == true {
            close()
            return
        }
        if session.state == .locked, let url = session.fileURL, session.hasTouchID(for: url) {
            await session.unlockWithTouchID(fileURL: url)
        }
        guard session.state == .unlocked else {
            NSApp.activate()
            openMainWindow?()
            return
        }
        show()
    }

    private func show() {
        let panel = panel ?? makePanel()
        self.panel = panel
        // a fresh view each time: empty query, nothing selected
        panel.contentView = NSHostingView(rootView: QuickSearchView { [weak self] in self?.close() }.environment(session))
        panel.center()
        panel.makeKeyAndOrderFront(nil)
    }

    func close() {
        panel?.orderOut(nil)
        // drops the view and with it the shown entries
        panel?.contentView = nil
    }

    private func makePanel() -> NSPanel {
        let panel = QuickSearchPanel(
            contentRect: NSRect(x: 0, y: 0, width: 560, height: 380),
            styleMask: [.nonactivatingPanel, .titled, .fullSizeContentView],
            backing: .buffered, defer: true
        )
        panel.titleVisibility = .hidden
        panel.titlebarAppearsTransparent = true
        for button in [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton] {
            panel.standardWindowButton(button)?.isHidden = true
        }
        panel.isMovableByWindowBackground = true
        panel.level = .floating
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        panel.hidesOnDeactivate = false
        panel.isReleasedWhenClosed = false
        panel.delegate = self
        return panel
    }

    /// Clicking elsewhere closes the panel.
    func windowDidResignKey(_ notification: Notification) {
        close()
    }
}

private final class QuickSearchPanel: NSPanel {
    override var canBecomeKey: Bool { true }

    /// Escape.
    override func cancelOperation(_ sender: Any?) {
        (delegate as? QuickSearch)?.close()
    }
}

/// Search field and results. Return copies the password, ⌘B the username, ⌘T the one-time code.
struct QuickSearchView: View {
    let done: () -> Void

    @Environment(VaultSession.self) private var session
    @State private var query = ""
    @State private var results: [EntrySummary] = []
    @State private var selection: String?
    @FocusState private var focused: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Image(systemName: "magnifyingglass").font(.title2).foregroundStyle(.secondary)
                TextField("Search Weakbox", text: $query)
                    .textFieldStyle(.plain)
                    .font(.title2)
                    .focused($focused)
                    .onSubmit { copy(.password) }
                    .onKeyPress(.downArrow) { move(1) }
                    .onKeyPress(.upArrow) { move(-1) }
            }
            .padding(16)
            Divider()
            List(results, id: \.id, selection: $selection) { entry in
                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.title).font(.headline)
                    if !entry.username.isEmpty {
                        Text(entry.username).font(.subheadline).foregroundStyle(.secondary)
                    }
                }
                .padding(.vertical, 2)
            }
            .contextMenu(forSelectionType: String.self) { _ in } primaryAction: { _ in copy(.password) }
            .overlay {
                if results.isEmpty {
                    Text(query.trimmingCharacters(in: .whitespaces).isEmpty ? "Type to search" : "No Results")
                        .foregroundStyle(.secondary)
                }
            }
            Divider()
            HStack(spacing: 16) {
                hint("Password", key: "\u{21A9}") { copy(.password) }
                hint("Username", key: "\u{2318}B") { copy(.username) }
                    .keyboardShortcut("b")
                hint("One-Time Code", key: "\u{2318}T") { copy(.oneTimeCode) }
                    .keyboardShortcut("t")
                Spacer()
            }
            .buttonStyle(.borderless)
            .font(.callout)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .disabled(selection == nil)
        }
        .frame(width: 560, height: 380)
        .background(.regularMaterial)
        // the hidden title bar still reserves space at the top
        .ignoresSafeArea()
        .onAppear { focused = true }
        .onChange(of: query) {
            results = session.search(query)
            selection = results.first?.id
        }
        .onChange(of: session.state) {
            if session.state != .unlocked { done() }
        }
    }

    private func hint(_ title: String, key: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 4) {
                Text(key).foregroundStyle(.secondary)
                Text(title)
            }
        }
    }

    private func move(_ step: Int) -> KeyPress.Result {
        guard !results.isEmpty else { return .handled }
        let index = selection.flatMap { id in results.firstIndex { $0.id == id } } ?? -1
        selection = results[min(max(index + step, 0), results.count - 1)].id
        return .handled
    }

    private func copy(_ field: VaultSession.CopyField) {
        guard let id = selection, session.copy(field, ofEntry: id) else {
            NSSound.beep()
            return
        }
        done()
    }
}
