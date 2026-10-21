import SwiftUI

/// UserDefaults keys of the settings window (read by `VaultSession` and `AutoLockMonitor`) and app state.
enum Preferences {
    /// Bool: save after every edit.
    static let autoSave = "autoSave"
    /// Int: lock after this many minutes without keyboard or mouse input; 0 = never.
    static let autoLockMinutes = "autoLockMinutes"
    /// Bool: lock when the Mac sleeps, the screen locks or the screen saver starts.
    static let lockOnSleep = "lockOnSleep"
    /// Bool: ⇧⌘Space opens Quick Search from any app.
    static let quickSearch = "quickSearch"
    /// String: path of the database opened or created last, chosen again at launch.
    static let lastDatabase = "lastDatabase"

    static func register(in defaults: UserDefaults) {
        defaults.register(defaults: [autoSave: true, autoLockMinutes: 5, lockOnSleep: true, quickSearch: true])
    }
}

/// Cmd+, window.
struct SettingsView: View {
    @AppStorage(Preferences.autoSave) private var autoSave = true
    @AppStorage(Preferences.autoLockMinutes) private var autoLockMinutes = 5
    @AppStorage(Preferences.lockOnSleep) private var lockOnSleep = true
    @AppStorage(Preferences.quickSearch) private var quickSearchOn = true
    @Environment(QuickSearch.self) private var quickSearch

    var body: some View {
        Form {
            Section {
                Toggle("Save changes automatically", isOn: $autoSave)
            } footer: {
                Text("KDBX 3.1 databases are saved by hand, because the first save upgrades them to KDBX 4.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Section {
                Picker("Lock after inactivity", selection: $autoLockMinutes) {
                    Text("Never").tag(0)
                    ForEach([1, 2, 5, 10, 15, 30, 60], id: \.self) { Text("\($0) min").tag($0) }
                }
                Toggle("Lock when the Mac sleeps or the screen locks", isOn: $lockOnSleep)
            } footer: {
                Text("Unsaved changes are saved before locking when automatic saving is on. An open entry editor is closed without saving.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Section {
                Toggle("Open Quick Search with \(QuickSearch.shortcutLabel)", isOn: $quickSearchOn)
            } footer: {
                Group {
                    if quickSearch.shortcutTaken {
                        Text("\(QuickSearch.shortcutLabel) is already used by another app or by macOS.")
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
        .frame(width: 440)
        .fixedSize()
    }
}
