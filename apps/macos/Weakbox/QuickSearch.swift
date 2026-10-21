import AppKit
import Carbon.HIToolbox
import Observation
import SwiftUI
import WeakboxKit

/// A global shortcut (default ⇧⌘Space) from any app: a floating search panel that copies a field of an entry and closes again.
/// The panel does not activate Weakbox, so the previous app stays in front for pasting.
@MainActor
@Observable
final class QuickSearch: NSObject, NSWindowDelegate {
    /// The shortcut is on but another app (or macOS) already uses it.
    private(set) var shortcutTaken = false
    /// Opens (or brings back) the main window; set by a view that has `openWindow`.
    @ObservationIgnored var openMainWindow: (() -> Void)?

    @ObservationIgnored private let session: VaultSession
    @ObservationIgnored private var panel: NSPanel?
    @ObservationIgnored private var hotKey: EventHotKeyRef?
    @ObservationIgnored private var handler: EventHandlerRef?
    /// The shortcut currently registered, or refused because it is taken; nil while off.
    @ObservationIgnored private var active: Shortcut?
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

    /// Registers, moves or unregisters the shortcut to match the settings.
    private func updateHotKey() {
        let wanted = session.defaults.bool(forKey: Preferences.quickSearch)
            ? Shortcut.stored(in: session.defaults) : nil
        guard wanted != active else { return }
        if let hotKey { UnregisterEventHotKey(hotKey) }
        hotKey = nil
        shortcutTaken = false
        active = wanted
        guard let wanted else { return }
        installHandler()
        var ref: EventHotKeyRef?
        let id = EventHotKeyID(signature: OSType(0x5745_4B42), id: 1) // "WEKB"
        let status = RegisterEventHotKey(
            wanted.keyCode, wanted.modifiers, id, GetApplicationEventTarget(), 0, &ref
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
                HStack(spacing: 10) {
                    EntryIconView(icon: entry.icon, size: 24)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(entry.title).font(.headline)
                        if !entry.username.isEmpty {
                            Text(entry.username).font(.subheadline).foregroundStyle(.secondary)
                        }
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

/// A key plus modifiers, as Carbon registers it.
struct Shortcut: Equatable {
    /// Carbon virtual key code.
    var keyCode: UInt32
    /// Carbon flags: `cmdKey`, `shiftKey`, `optionKey`, `controlKey`.
    var modifiers: UInt32

    static let standard = Shortcut(keyCode: UInt32(kVK_Space), modifiers: UInt32(cmdKey | shiftKey))

    init(keyCode: UInt32, modifiers: UInt32) {
        self.keyCode = keyCode
        self.modifiers = modifiers
    }

    /// A keyDown with Command, Control or Option held; Shift alone would hijack normal typing.
    init?(event: NSEvent) {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        guard !flags.isDisjoint(with: [.command, .control, .option]) else { return nil }
        var modifiers = 0
        if flags.contains(.command) { modifiers |= cmdKey }
        if flags.contains(.shift) { modifiers |= shiftKey }
        if flags.contains(.option) { modifiers |= optionKey }
        if flags.contains(.control) { modifiers |= controlKey }
        self.init(keyCode: UInt32(event.keyCode), modifiers: UInt32(modifiers))
    }

    static func stored(in defaults: UserDefaults) -> Shortcut {
        Shortcut(
            keyCode: UInt32(clamping: defaults.integer(forKey: Preferences.quickSearchKeyCode)),
            modifiers: UInt32(clamping: defaults.integer(forKey: Preferences.quickSearchModifiers))
        )
    }

    /// Menu order: ⌃⌥⇧⌘ then the key.
    var label: String {
        var text = ""
        if modifiers & UInt32(controlKey) != 0 { text += "\u{2303}" }
        if modifiers & UInt32(optionKey) != 0 { text += "\u{2325}" }
        if modifiers & UInt32(shiftKey) != 0 { text += "\u{21E7}" }
        if modifiers & UInt32(cmdKey) != 0 { text += "\u{2318}" }
        return text + (Self.keyNames[Int(keyCode)] ?? "Key \(keyCode)")
    }

    /// US layout names; the label should not change with the input source.
    private static let keyNames: [Int: String] = [
        kVK_ANSI_A: "A", kVK_ANSI_B: "B", kVK_ANSI_C: "C", kVK_ANSI_D: "D", kVK_ANSI_E: "E",
        kVK_ANSI_F: "F", kVK_ANSI_G: "G", kVK_ANSI_H: "H", kVK_ANSI_I: "I", kVK_ANSI_J: "J",
        kVK_ANSI_K: "K", kVK_ANSI_L: "L", kVK_ANSI_M: "M", kVK_ANSI_N: "N", kVK_ANSI_O: "O",
        kVK_ANSI_P: "P", kVK_ANSI_Q: "Q", kVK_ANSI_R: "R", kVK_ANSI_S: "S", kVK_ANSI_T: "T",
        kVK_ANSI_U: "U", kVK_ANSI_V: "V", kVK_ANSI_W: "W", kVK_ANSI_X: "X", kVK_ANSI_Y: "Y",
        kVK_ANSI_Z: "Z",
        kVK_ANSI_0: "0", kVK_ANSI_1: "1", kVK_ANSI_2: "2", kVK_ANSI_3: "3", kVK_ANSI_4: "4",
        kVK_ANSI_5: "5", kVK_ANSI_6: "6", kVK_ANSI_7: "7", kVK_ANSI_8: "8", kVK_ANSI_9: "9",
        kVK_ANSI_Minus: "-", kVK_ANSI_Equal: "=", kVK_ANSI_LeftBracket: "[", kVK_ANSI_RightBracket: "]",
        kVK_ANSI_Semicolon: ";", kVK_ANSI_Quote: "'", kVK_ANSI_Backslash: "\\", kVK_ANSI_Comma: ",",
        kVK_ANSI_Period: ".", kVK_ANSI_Slash: "/", kVK_ANSI_Grave: "`",
        kVK_Space: "Space", kVK_Return: "\u{21A9}", kVK_Tab: "\u{21E5}", kVK_Delete: "\u{232B}",
        kVK_Escape: "\u{238B}",
        kVK_LeftArrow: "\u{2190}", kVK_RightArrow: "\u{2192}", kVK_UpArrow: "\u{2191}", kVK_DownArrow: "\u{2193}",
        kVK_F1: "F1", kVK_F2: "F2", kVK_F3: "F3", kVK_F4: "F4", kVK_F5: "F5", kVK_F6: "F6",
        kVK_F7: "F7", kVK_F8: "F8", kVK_F9: "F9", kVK_F10: "F10", kVK_F11: "F11", kVK_F12: "F12",
    ]
}
