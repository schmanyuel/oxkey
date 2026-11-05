import AppKit
import SwiftUI

@main
struct OxkeyApp: App {
    @State private var session: VaultSession
    @State private var quickSearch: QuickSearch
    @State private var browser: BrowserService
    @State private var sshAgent: SSHAgentService
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate

    init() {
        let session = VaultSession(autoFill: AutoFillShare())
        _session = State(initialValue: session)
        _quickSearch = State(initialValue: QuickSearch(session: session))
        _browser = State(initialValue: BrowserService(session: session))
        _sshAgent = State(initialValue: SSHAgentService(session: session))
    }

    var body: some Scene {
        // One session, one window: Window instead of WindowGroup (no "+" tab / second windows).
        Window("Oxkey", id: "main") {
            Group {
                if session.state == .unlocked {
                    BrowserView()
                        .transition(.opacity.combined(with: .scale(scale: 0.98)))
                } else {
                    UnlockView()
                        .transition(.opacity)
                }
            }
            // Only unlocking is animated: locking must hide the vault at once.
            .animation(
                session.state == .unlocked && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
                    ? .easeInOut(duration: 0.35) : nil,
                value: session.state == .unlocked)
            .background(HorizonBackground(inVault: session.state == .unlocked))
            .background(WindowGuard(session: session))
            .background(MainWindowOpener(quickSearch: quickSearch, browser: browser))
            .modifier(SessionDialogs(session: session))
            .modifier(ImportFlow(session: session))
            // last, so the sheets above (import review) see the session too
            .environment(session)
            .onAppear { appDelegate.session = session }
        }
        .defaultSize(width: 960, height: 600)
        .windowResizability(.contentMinSize)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("New Entry") { session.beginNewEntry() }
                    .keyboardShortcut("n")
                    .disabled(session.state != .unlocked || session.editor != nil)
                Button("Edit Entry") { session.beginEditSelected() }
                    .keyboardShortcut("e")
                    .disabled(session.state != .unlocked || session.selectedEntryId == nil || session.editor != nil)
                Divider()
                Button("New Database…") { session.requestCreate() }
                    .keyboardShortcut("n", modifiers: [.command, .shift])
                    .disabled(session.state == .unlocking || session.isSaving || session.editor != nil)
                Button("Open…") { session.requestOpen() }
                    .keyboardShortcut("o")
                    .disabled(session.state == .unlocking || session.isSaving || session.editor != nil)
                Button("Import…") { session.importRequested = true }
                    .disabled(session.state != .unlocked || session.editor != nil)
                Button("Download Website Icons…") { session.iconOffer = .database }
                    .disabled(session.state != .unlocked || session.editor != nil || session.iconProgress != nil)
                Button("Audit Passwords…") { session.beginAudit() }
                    .disabled(session.state != .unlocked || session.editor != nil)
                Button("SSH Keys…") { session.showsSSHKeys = true }
                    .disabled(session.state != .unlocked || session.editor != nil)
                Button("Save") { Task { await session.saveRequested() } }
                    .keyboardShortcut("s")
                    .disabled(!session.isDirty || session.isSaving)
                Button("Save a Copy…") { session.chooseCopyLocation() }
                    .disabled(session.state != .unlocked || session.editor != nil)
                Button("Change Master Key…") { session.showsCredentials = true }
                    .disabled(session.state != .unlocked || session.isSaving || session.editor != nil)
                Button("Encryption…") { session.showsEncryption = true }
                    .disabled(session.state != .unlocked || session.isSaving || session.editor != nil)
                Button("Lock") { session.requestLock() }
                    .keyboardShortcut("l")
                    .disabled(session.state != .unlocked || session.isSaving || session.editor != nil)
            }
            CommandGroup(after: .appInfo) {
                Button("Third-Party Notices") {
                    if let notices = Bundle.main.url(forResource: "THIRD_PARTY_NOTICES", withExtension: "md") {
                        NSWorkspace.shared.open(notices)
                    }
                }
            }
        }

        // Opened from the browser extension ("Open generator"); the settings are the editor's.
        Window("Password Generator", id: "generator") {
            PasswordGeneratorView(onUse: nil)
        }
        .windowResizability(.contentSize)

        Settings { SettingsView().environment(quickSearch).environment(browser).environment(sshAgent).environment(session) }
    }
}

/// Quit asks about unsaved edits first. Owns the auto-lock monitor for the app's lifetime.
final class AppDelegate: NSObject, NSApplicationDelegate {
    @MainActor var session: VaultSession? {
        didSet { autoLock = session.map(AutoLockMonitor.init) }
    }
    @MainActor private var autoLock: AutoLockMonitor?

    @MainActor
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard let session else { return .terminateNow }
        return session.requestLock(then: .quit) ? .terminateNow : .terminateCancel
    }
}

/// The alerts that can come from menu commands as well as from the browser.
private struct SessionDialogs: ViewModifier {
    @Bindable var session: VaultSession

    func body(content: Content) -> some View {
        content
            .alert(
                "Do you want to save the changes to \u{201C}\(session.fileURL?.lastPathComponent ?? "this database")\u{201D}?",
                isPresented: $session.pendingUnsavedPrompt
            ) {
                // The actions read session.pendingAction, which dismissal does not reset.
                Button("Save") { Task { await session.resolveUnsavedPrompt(save: true) } }
                Button("Discard", role: .destructive) { Task { await session.resolveUnsavedPrompt(save: false) } }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("Your changes will be lost if you don\u{2019}t save them.")
            }
            .alert("Upgrade to KDBX 4?", isPresented: $session.pendingUpgradePrompt) {
                Button("Upgrade and Save") { Task { await session.resolveUpgradePrompt(upgrade: true) } }
                Button("Cancel", role: .cancel) { Task { await session.resolveUpgradePrompt(upgrade: false) } }
            } message: {
                Text("This database will be upgraded to KDBX 4. Very old KeePass versions (before 2.35) cannot open it afterwards.")
            }
            .alert(
                session.changedOnDisk ? "Database changed on disk" : "Something went wrong",
                isPresented: Binding(get: { session.actionError != nil }, set: { if !$0 { session.actionError = nil; session.saveFailed = false } })
            ) {
                if session.changedOnDisk {
                    Button("Save a Copy…") { session.chooseCopyLocation() }
                    Button("Reopen Database", role: .destructive) { session.reopen() }
                    Button("Keep Editing", role: .cancel) {}
                } else if session.saveFailed {
                    Button("Save a Copy…") { session.chooseCopyLocation() }
                    Button("OK", role: .cancel) {}
                } else {
                    Button("OK", role: .cancel) {}
                }
            } message: {
                Text(session.actionAlertMessage)
            }
            // `presenting` hands the actions the scope as it was when the alert appeared.
            .alert(
                iconOfferTitle,
                isPresented: Binding(get: { session.iconOffer != nil }, set: { if !$0 { session.iconOffer = nil } }),
                presenting: session.iconOffer
            ) { scope in
                if session.iconCandidates(scope).values.joined().isEmpty {
                    Button("OK", role: .cancel) {}
                } else {
                    Button("Download") { session.downloadIcons(scope) }
                    Button("Not Now", role: .cancel) {}
                }
            } message: { scope in
                if !session.iconCandidates(scope).values.joined().isEmpty {
                    Text("Oxkey contacts each website once to fetch its icon. Entries that already have an icon are not changed.")
                }
            }
            .alert(
                "Website Icons",
                isPresented: Binding(get: { session.iconSummary != nil }, set: { if !$0 { session.iconSummary = nil } }),
                presenting: session.iconSummary
            ) { _ in
                Button("OK", role: .cancel) {}
            } message: { summary in
                Text(summary)
            }
    }

    private var iconOfferTitle: String {
        let n = session.iconOffer.map { session.iconCandidates($0).values.joined().count } ?? 0
        return switch n {
        case 0: "No entries need a website icon."
        case 1: "Download website icons for 1 entry?"
        default: "Download website icons for \(n) entries?"
        }
    }
}

/// Lets Quick Search and the browser bridge open windows (the main window after it was closed,
/// the generator).
private struct MainWindowOpener: View {
    let quickSearch: QuickSearch
    let browser: BrowserService
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        Color.clear.onAppear {
            quickSearch.openMainWindow = { openWindow(id: "main") }
            browser.openWindow = { openWindow(id: $0) }
        }
    }
}

/// Marks the window as edited while there are unsaved changes and asks before closing it.
/// Keeps the window dark (titlebar included) behind the always-dark unlock screen and vault.
private struct WindowGuard: NSViewRepresentable {
    let session: VaultSession

    func makeCoordinator() -> Coordinator { Coordinator() }
    func makeNSView(context: Context) -> NSView {
        // updateNSView runs before the view has a window and not again while locked, so the
        // first window style has to come from here
        let anchor = WindowAnchor()
        let coordinator = context.coordinator
        anchor.onWindow = { coordinator.style($0) }
        return anchor
    }

    func updateNSView(_ view: NSView, context: Context) {
        let dirty = session.isDirty
        let coordinator = context.coordinator
        coordinator.locked = session.state != .unlocked
        DispatchQueue.main.async {
            guard let window = view.window else { return }
            window.isDocumentEdited = dirty
            coordinator.style(window)
            if coordinator.closeGuard == nil || window.delegate !== coordinator.closeGuard {
                let guardian = CloseGuard(session: session, original: window.delegate)
                coordinator.closeGuard = guardian
                window.delegate = guardian
            }
        }
    }

    @MainActor final class Coordinator {
        var closeGuard: CloseGuard?
        var locked = true
        private weak var styled: NSWindow?
        private var observers: [NSObjectProtocol] = []
        private var transparency: NSKeyValueObservation?

        /// The titlebar is see-through, locked and unlocked, so the horizon gradient runs under it
        /// instead of a band of material. fullSizeContentView stays on afterwards: taking it off again breaks the
        /// toolbar layout of the unlocked window. Re-applied when the window gains or loses focus
        /// (Touch ID prompt), which otherwise brings the bar back.
        func style(_ window: NSWindow) {
            window.appearance = NSAppearance(named: .darkAqua)
            window.titlebarAppearsTransparent = true
            // no hairline under the toolbar: the vault look is one continuous surface
            window.titlebarSeparatorStyle = .none
            window.titleVisibility = locked ? .hidden : .visible
            if locked { window.styleMask.insert(.fullSizeContentView) }
            guard styled !== window else { return }
            styled = window
            // the system turns the transparency off again once the window is key; put it back
            transparency = window.observe(\.titlebarAppearsTransparent) { [weak self] _, _ in
                MainActor.assumeIsolated {
                    if let self, let window = self.styled, !window.titlebarAppearsTransparent {
                        window.titlebarAppearsTransparent = true
                    }
                }
            }
            observers = [NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification].map {
                NotificationCenter.default.addObserver(forName: $0, object: window, queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated {
                        if let self, let window = self.styled { self.style(window) }
                    }
                }
            }
        }
    }
}

private final class WindowAnchor: NSView {
    var onWindow: ((NSWindow) -> Void)?

    override func viewDidMoveToWindow() {
        if let window { onWindow?(window) }
    }
}

/// Window delegate that vetoes closing with unsaved edits and forwards everything else to SwiftUI's delegate.
final class CloseGuard: NSObject, NSWindowDelegate {
    private let session: VaultSession
    private nonisolated(unsafe) let original: NSWindowDelegate?

    @MainActor init(session: VaultSession, original: NSWindowDelegate?) {
        self.session = session
        self.original = original
    }

    override func responds(to aSelector: Selector!) -> Bool {
        super.responds(to: aSelector) || (original?.responds(to: aSelector) ?? false)
    }

    override func forwardingTarget(for aSelector: Selector!) -> Any? {
        original?.responds(to: aSelector) == true ? original : super.forwardingTarget(for: aSelector)
    }

    @MainActor
    func windowShouldClose(_ sender: NSWindow) -> Bool {
        if original?.windowShouldClose?(sender) == false { return false }
        return session.requestLock(then: .closeWindow)
    }
}
