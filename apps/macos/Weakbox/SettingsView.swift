import SwiftUI

/// UserDefaults keys of the settings window (read by `VaultSession` and `AutoLockMonitor`) and app state.
enum Preferences {
    /// Bool: save after every edit.
    static let autoSave = "autoSave"
    /// Int: lock after this many minutes without keyboard or mouse input; 0 = never.
    static let autoLockMinutes = "autoLockMinutes"
    /// Bool: lock when the Mac sleeps, the screen locks or the screen saver starts.
    static let lockOnSleep = "lockOnSleep"
    /// String: path of the database opened or created last, chosen again at launch.
    static let lastDatabase = "lastDatabase"

    static func register(in defaults: UserDefaults) {
        defaults.register(defaults: [autoSave: true, autoLockMinutes: 5, lockOnSleep: true])
    }
}

/// Cmd+, window.
struct SettingsView: View {
    @AppStorage(Preferences.autoSave) private var autoSave = true
    @AppStorage(Preferences.autoLockMinutes) private var autoLockMinutes = 5
    @AppStorage(Preferences.lockOnSleep) private var lockOnSleep = true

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
        }
        .formStyle(.grouped)
        .frame(width: 440)
        .fixedSize()
    }
}
