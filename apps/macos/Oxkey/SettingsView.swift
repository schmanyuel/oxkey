import Carbon.HIToolbox
import SwiftUI

/// UserDefaults keys of the settings window (read by `VaultSession` and `AutoLockMonitor`) and app state.
enum Preferences {
    /// Bool: save after every edit.
    static let autoSave = "autoSave"
    /// Int: lock after this many minutes without keyboard or mouse input; 0 = never.
    static let autoLockMinutes = "autoLockMinutes"
    /// Bool: lock when the Mac sleeps, the screen locks or the screen saver starts.
    static let lockOnSleep = "lockOnSleep"
    /// Bool: the Quick Search shortcut opens it from any app.
    static let quickSearch = "quickSearch"
    /// Int: Carbon virtual key code of the Quick Search shortcut.
    static let quickSearchKeyCode = "quickSearchKeyCode"
    /// Int: Carbon modifier flags of the Quick Search shortcut.
    static let quickSearchModifiers = "quickSearchModifiers"
    /// Bool: an entry saved with a URL and the default icon gets the website's favicon.
    static let downloadIcons = "downloadIcons"
    /// Bool: the browser extension may talk to the app (manifests written, socket open). Off by default.
    static let browserIntegration = "browserIntegration"
    /// String: more extension IDs (separated by spaces or commas) the browser manifests let in, for browsers that ID an unpacked extension themselves.
    static let browserExtensionIDs = "browserExtensionIDs"
    /// Bool: the browser extension may answer sites' passkey sign-in and creation; off hands them to the browser.
    static let browserPasskeys = "browserPasskeys"
    /// Bool: the SSH agent socket (`~/.ssh/oxkey-agent.sock`) serves the keys of the open database. Off by default.
    static let sshAgent = "sshAgent"
    /// String: path of the database opened or created last, chosen again at launch.
    static let lastDatabase = "lastDatabase"
    /// Int: days after typing the master password until Touch ID asks for it again; 0 = never.
    static let passwordPromptDays = "passwordPromptDays"
    /// Dictionary: database path -> Date the master password was last typed.
    static let passwordUnlocks = "passwordUnlocks"

    static func register(in defaults: UserDefaults) {
        defaults.register(defaults: [
            autoSave: true, autoLockMinutes: 5, lockOnSleep: true, quickSearch: true, downloadIcons: true,
            passwordPromptDays: 7,
            browserIntegration: false, browserPasskeys: true, sshAgent: false,
            quickSearchKeyCode: Int(Shortcut.standard.keyCode),
            quickSearchModifiers: Int(Shortcut.standard.modifiers),
        ])
    }
}

/// Cmd+, window.
struct SettingsView: View {
    @AppStorage(Preferences.autoSave) private var autoSave = true
    @AppStorage(Preferences.autoLockMinutes) private var autoLockMinutes = 5
    @AppStorage(Preferences.lockOnSleep) private var lockOnSleep = true
    @AppStorage(Preferences.passwordPromptDays) private var passwordPromptDays = 7
    @AppStorage(Preferences.quickSearch) private var quickSearchOn = true
    @AppStorage(Preferences.downloadIcons) private var downloadIcons = true
    @AppStorage(Preferences.quickSearchKeyCode) private var keyCode = Int(Shortcut.standard.keyCode)
    @AppStorage(Preferences.quickSearchModifiers) private var modifiers = Int(Shortcut.standard.modifiers)
    @AppStorage(Preferences.browserIntegration) private var browserIntegration = false
    @AppStorage(Preferences.browserExtensionIDs) private var browserExtensionIDs = ""
    @AppStorage(Preferences.browserPasskeys) private var browserPasskeys = true
    @AppStorage(Preferences.sshAgent) private var sshAgentOn = false
    @Environment(QuickSearch.self) private var quickSearch
    @Environment(BrowserService.self) private var browser
    @Environment(SSHAgentService.self) private var sshAgent
    @Environment(VaultSession.self) private var session
    @Environment(\.openWindow) private var openWindow

    private var shortcut: Shortcut {
        Shortcut(keyCode: UInt32(clamping: keyCode), modifiers: UInt32(clamping: modifiers))
    }

    var body: some View {
        TabView {
            general.tabItem { Label("General", systemImage: "gearshape") }
            security.tabItem { Label("Security", systemImage: "lock.shield") }
            quickSearchTab.tabItem { Label("Quick Search", systemImage: "magnifyingglass") }
            browserTab.tabItem { Label("Browser", systemImage: "globe") }
        }
        .onAppear { browser.refreshPaired() }
        .frame(width: 500)
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.caption).foregroundStyle(.secondary)
    }

    private var general: some View {
        Form {
            Section {
                Toggle("Save changes automatically", isOn: $autoSave)
            } footer: {
                note("KDBX 3.1 databases are saved by hand, because the first save upgrades them to KDBX 4.")
            }
            Section {
                Toggle("Download website icons automatically", isOn: $downloadIcons)
            } footer: {
                note("When you save an entry that has a URL and the default icon, Oxkey contacts that website and uses its favicon as the entry's icon.")
            }
        }
        .formStyle(.grouped)
        .fixedSize(horizontal: false, vertical: true)
    }

    private var security: some View {
        Form {
            Section {
                Picker("Lock after inactivity", selection: $autoLockMinutes) {
                    Text("Never").tag(0)
                    ForEach([1, 2, 5, 10, 15, 30, 60], id: \.self) { Text("\($0) min").tag($0) }
                }
                Toggle("Lock when the Mac sleeps or the screen locks", isOn: $lockOnSleep)
            } header: {
                Text("Locking")
            } footer: {
                note("Unsaved changes are saved before locking when automatic saving is on. An open entry editor is closed without saving.")
            }
            Section {
                Picker("Ask for the master password again", selection: $passwordPromptDays) {
                    Text("Never").tag(0)
                    ForEach([7, 14, 30], id: \.self) { Text("Every \($0) days").tag($0) }
                }
            } header: {
                Text("Touch ID")
            } footer: {
                note("Even with Touch ID, so you do not forget it. Touch ID works again after you enter it.")
            }
            Section {
                Toggle("SSH agent", isOn: $sshAgentOn)
                if sshAgentOn {
                    LabeledContent("Socket") {
                        Text("~/.ssh/oxkey-agent.sock").textSelection(.enabled)
                    }
                    SSHConfigButton()
                    Button("Copy ssh config") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(SSHConfig.line, forType: .string)
                    }
                    if let error = sshAgent.error {
                        Text(error).font(.caption).foregroundStyle(.red)
                    }
                }
            } header: {
                Text("SSH")
            } footer: {
                note("Offers the keys of entries that have a KeeAgent.settings attachment (as KeePassXC writes it) while a database is unlocked. \u{201C}Add to ~/.ssh/config\u{201D} backs up your config and adds the lines at the top; or copy them yourself, or set SSH_AUTH_SOCK to the socket. Keys with a confirm constraint ask for Touch ID on every use.")
            }
            Section {
                LabeledContent("Cipher, memory and unlock time") {
                    Button("Encryption\u{2026}") {
                        session.showsEncryption = true
                        openWindow(id: "main")  // the sheet belongs to the main window
                        NSApp.activate()
                    }
                    .disabled(session.state != .unlocked || session.isSaving || session.editor != nil)
                }
            } header: {
                Text("Database encryption")
            } footer: {
                note(session.state == .unlocked
                    ? "Applies to the open database. Also in the File menu."
                    : "Unlock a database first. Set per database.")
            }
        }
        .formStyle(.grouped)
        .fixedSize(horizontal: false, vertical: true)
    }

    private var quickSearchTab: some View {
        Form {
            Section {
                Toggle("Open Quick Search from any app", isOn: $quickSearchOn)
                LabeledContent("Shortcut") {
                    HStack {
                        ShortcutRecorder(shortcut: shortcut) { keyCode = Int($0.keyCode); modifiers = Int($0.modifiers) }
                        Button("Reset") { keyCode = Int(Shortcut.standard.keyCode); modifiers = Int(Shortcut.standard.modifiers) }
                            .disabled(shortcut == .standard)
                    }
                }
                .disabled(!quickSearchOn)
            } footer: {
                Group {
                    if quickSearch.shortcutTaken {
                        Text("\(shortcut.label) is already used by another app or by macOS.")
                            .foregroundStyle(.red)
                    } else {
                        Text("Works from any app. Return copies the password, \u{2318}B the username, \u{2318}T the one-time code.")
                            .foregroundStyle(.secondary)
                    }
                }
                .font(.caption)
            }
        }
        .formStyle(.grouped)
        .fixedSize(horizontal: false, vertical: true)
    }

    private var browserTab: some View {
        Form {
            Section {
                Toggle("Browser integration", isOn: $browserIntegration)
                Toggle("Use passkeys from Oxkey", isOn: $browserPasskeys)
                    .disabled(!browserIntegration)
            } footer: {
                note("Lets the Oxkey extension fill and save logins and sign in with passkeys (with passkeys off, sites get the browser's own dialog). The extension is installed separately; each browser is paired once.")
            }
            Section {
                TextField("Extra extension IDs", text: $browserExtensionIDs)
                    .disabled(!browserIntegration)
                    .autocorrectionDisabled()
            } footer: {
                note("Only for a browser that gives the unpacked extension an ID of its own (Search shows it in its extension list): paste it here, separated by spaces, and pair again.")
            }
            Section {
                if browser.paired.isEmpty {
                    Text("No browser paired yet").foregroundStyle(.secondary)
                }
                ForEach(browser.paired) { paired in
                    LabeledContent {
                        Button("Remove") { browser.removePairing(id: paired.id) }
                    } label: {
                        Text(paired.browser)
                        Text("Paired \(paired.paired.formatted(date: .abbreviated, time: .omitted))")
                    }
                }
            } header: {
                Text("Paired browsers")
            } footer: {
                note("Works with Brave, Helium, Chrome, Chromium, Vivaldi, Arc, Edge and Firefox.")
            }
        }
        .formStyle(.grouped)
        .fixedSize(horizontal: false, vertical: true)
    }
}

/// Shows the shortcut; a click waits for the next key combination.
private struct ShortcutRecorder: View {
    let shortcut: Shortcut
    let onChange: (Shortcut) -> Void

    @State private var monitor: Any?
    @State private var resignObserver: Any?

    var body: some View {
        Button(monitor == nil ? shortcut.label : "Type shortcut\u{2026}") {
            monitor == nil ? start() : stop()
        }
        .onDisappear(perform: stop)
    }

    private func start() {
        // the monitor sees every Oxkey window: only record while this one is key
        let window = NSApp.keyWindow
        resignObserver = NotificationCenter.default.addObserver(
            forName: NSWindow.didResignKeyNotification, object: window, queue: .main
        ) { _ in MainActor.assumeIsolated { stop() } }  // queue: .main
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            guard event.window === window else {
                stop()
                return event
            }
            if event.keyCode == UInt16(kVK_Escape) {
                stop()
            } else if let picked = Shortcut(event: event) {
                onChange(picked)
                stop()
            }
            // swallowed either way; a key without Command/Control/Option keeps waiting
            return nil
        }
    }

    private func stop() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        if let resignObserver { NotificationCenter.default.removeObserver(resignObserver) }
        resignObserver = nil
    }
}
