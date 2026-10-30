import AppKit
import Carbon.HIToolbox
import Observation
import SwiftUI
import OxkeyKit

/// A global shortcut (default ⇧⌘Space) from any app: a floating search panel that copies a field of an entry and closes again.
/// The panel does not activate Oxkey, so the previous app stays in front for pasting.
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
        await session.unlockInteractively { openMainWindow?() }
        guard session.state == .unlocked else { return }
        show()
    }

    private func show() {
        let panel = panel ?? makePanel()
        self.panel = panel
        // a fresh view each time: empty query, nothing selected
        panel.contentView = NSHostingView(rootView: QuickSearchView(done: { [weak self] in self?.close() }, edit: { [weak self] id in self?.edit(entryId: id) }).environment(session))
        panel.center()
        panel.makeKeyAndOrderFront(nil)
    }

    /// Closes the panel and shows the entry in the main window's editor.
    private func edit(entryId: String) {
        close()
        session.show(entryId: entryId)
        openMainWindow?()
        NSApp.activate()
        session.beginEditSelected()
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

/// Search field and results. Return copies the password, ⌘B the username, ⌘T the one-time code, ⌘E opens the entry in the editor.
struct QuickSearchView: View {
    let done: () -> Void
    let edit: (String) -> Void

    @Environment(VaultSession.self) private var session
    @State private var query = ""
    @State private var results: [EntrySummary] = []
    @State private var selection: String?
    @FocusState private var focused: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Image(systemName: "magnifyingglass").font(.title2).foregroundStyle(.secondary)
                TextField("Search Oxkey", text: $query)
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
                    EntryIconView(icon: entry.icon, size: 26, title: entry.title)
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
                hint("Edit", key: "\u{2318}E") {
                    if let id = selection { edit(id) } else { NSSound.beep() }
                }
                .keyboardShortcut("e")
                Spacer()
            }
            .buttonStyle(.borderless)
            .font(.callout)
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            // not disabled without a selection: dimmed hints were unreadable, and copy() beeps
        }
        // fills the panel, whose hidden title bar adds to the content height
        .frame(maxWidth: .infinity, maxHeight: .infinity)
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

    /// A keyDown with Command, Control or Option held; Shift alone would hijack normal typing. A key
    /// without a name (a media key, say) is refused, so the label never shows a bare key code.
    init?(event: NSEvent) {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        guard !flags.isDisjoint(with: [.command, .control, .option]),
              Self.keyName(UInt32(event.keyCode)) != nil
        else { return nil }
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
        return text + (Self.keyName(keyCode) ?? "Key \(keyCode)")
    }

    /// Keys that type nothing get the glyphs macOS menus use; keys that type a character are named
    /// by what they type on the current keyboard layout, as in menus (the key US layouts call Z is
    /// Y on a German keyboard).
    static func keyName(_ keyCode: UInt32) -> String? {
        specialKeyNames[Int(keyCode)] ?? typedCharacter(keyCode)
    }

    private static let specialKeyNames: [Int: String] = [
        kVK_Space: "Space", kVK_Return: "\u{21A9}", kVK_Tab: "\u{21E5}", kVK_Delete: "\u{232B}",
        kVK_ForwardDelete: "\u{2326}", kVK_Escape: "\u{238B}", kVK_Help: "Help",
        kVK_Home: "\u{2196}", kVK_End: "\u{2198}", kVK_PageUp: "\u{21DE}", kVK_PageDown: "\u{21DF}",
        kVK_LeftArrow: "\u{2190}", kVK_RightArrow: "\u{2192}", kVK_UpArrow: "\u{2191}", kVK_DownArrow: "\u{2193}",
        kVK_ANSI_KeypadEnter: "\u{2324}", kVK_ANSI_KeypadClear: "\u{2327}",
        kVK_F1: "F1", kVK_F2: "F2", kVK_F3: "F3", kVK_F4: "F4", kVK_F5: "F5", kVK_F6: "F6",
        kVK_F7: "F7", kVK_F8: "F8", kVK_F9: "F9", kVK_F10: "F10", kVK_F11: "F11", kVK_F12: "F12",
        kVK_F13: "F13", kVK_F14: "F14", kVK_F15: "F15", kVK_F16: "F16", kVK_F17: "F17",
        kVK_F18: "F18", kVK_F19: "F19", kVK_F20: "F20",
        kVK_JIS_Eisu: "\u{82F1}\u{6570}", kVK_JIS_Kana: "\u{304B}\u{306A}",
    ]

    /// What the key types without modifiers on the current keyboard layout, uppercased; nil for a
    /// key that types nothing visible.
    private static func typedCharacter(_ keyCode: UInt32) -> String? {
        guard let source = TISCopyCurrentKeyboardLayoutInputSource()?.takeRetainedValue(),
              let raw = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData)
        else { return nil }
        let layout = Unmanaged<CFData>.fromOpaque(raw).takeUnretainedValue() as Data
        var deadKeyState: UInt32 = 0
        var chars = [UniChar](repeating: 0, count: 4)
        var length = 0
        let status = layout.withUnsafeBytes { bytes in
            UCKeyTranslate(
                bytes.bindMemory(to: UCKeyboardLayout.self).baseAddress, UInt16(keyCode),
                UInt16(kUCKeyActionDisplay), 0, UInt32(LMGetKbdType()),
                OptionBits(kUCKeyTranslateNoDeadKeysBit), &deadKeyState, chars.count, &length, &chars
            )
        }
        guard status == noErr, length > 0 else { return nil }
        let text = String(utf16CodeUnits: chars, count: length)
        guard !text.unicodeScalars.contains(where: { CharacterSet.whitespacesAndNewlines.union(.controlCharacters).contains($0) })
        else { return nil }
        return text.uppercased()
    }
}
