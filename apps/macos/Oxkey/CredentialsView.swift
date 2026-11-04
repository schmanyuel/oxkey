import AppKit
import SwiftUI
import OxkeyKit

/// Picking and creating key files; shared by the unlock screen and the change-master-key sheet.
enum KeyFilePanel {
    static func choose() -> URL? {
        let panel = NSOpenPanel()
        panel.title = "Choose Key File"
        return panel.runModal() == .OK ? panel.url : nil
    }

    /// Asks where to put a new key file and writes it. Nil if the user cancels. An existing file
    /// is never replaced: that would lock every database that uses it.
    static func createNew() throws -> URL? {
        let panel = NSSavePanel()
        panel.title = "Create Key File"
        panel.message = "Store the key file apart from the database, and keep a backup of it."
        panel.nameFieldStringValue = "Oxkey.keyx"
        guard panel.runModal() == .OK, let url = panel.url else { return nil }
        if FileManager.default.fileExists(atPath: url.path) {
            throw VaultError.InvalidOperation(message: "\u{201C}\(url.lastPathComponent)\u{201D} already exists. Oxkey never replaces a key file, choose a new name.")
        }
        try generateKeyfile(path: url.path)
        return url
    }
}

/// Sheet: new password and key file for the open database. Written right away.
struct CredentialsView: View {
    @Environment(VaultSession.self) private var session
    @Environment(\.dismiss) private var dismiss

    @State private var password = ""
    @State private var confirm = ""
    @State private var keyfileURL: URL?
    @State private var error: String?
    @State private var isWorking = false

    private var mismatch: Bool { !confirm.isEmpty && password != confirm }
    private var canChange: Bool {
        (!password.isEmpty || keyfileURL != nil) && password == confirm && !isWorking
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 4) {
                Text("Change Master Key").font(.headline)
                Text("Sets the password and key file for \u{201C}\(session.fileURL?.lastPathComponent ?? "this database")\u{201D} and saves it right away. Enter the password again even if it stays the same.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }

            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 12, verticalSpacing: 10) {
                GridRow {
                    Text("Password").gridColumnAlignment(.trailing)
                    SecureField("Password", text: $password).labelsHidden()
                }
                GridRow {
                    Text("Repeat")
                    SecureField("Repeat password", text: $confirm).labelsHidden()
                }
                GridRow {
                    Text("Key File")
                    keyfileRow
                }
            }

            if keyfileURL != nil {
                Label("Without this key file the database cannot be opened. Keep a backup, apart from the database.", systemImage: "exclamationmark.triangle")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if mismatch {
                Label("The passwords do not match.", systemImage: "exclamationmark.triangle.fill")
                    .foregroundStyle(.red).font(.callout)
            }
            if let error {
                Label(error, systemImage: "exclamationmark.triangle.fill")
                    .foregroundStyle(.red).font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
            }

            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                    .disabled(isWorking)
                Button("Change") { Task { await change() } }
                    .keyboardShortcut(.defaultAction)
                    .disabled(!canChange)
            }
        }
        .padding(20)
        .frame(width: 440)
        .interactiveDismissDisabled(isWorking)
    }

    @ViewBuilder private var keyfileRow: some View {
        HStack(spacing: 8) {
            if let keyfileURL {
                Text(keyfileURL.lastPathComponent).lineLimit(1).truncationMode(.middle)
                Button { self.keyfileURL = nil } label: { Image(systemName: "xmark.circle.fill") }
                    .buttonStyle(.plain)
                    .help("Remove key file")
                    .accessibilityLabel("Remove key file")
            } else {
                Text("None").foregroundStyle(.secondary)
            }
            Spacer()
            Button("Choose\u{2026}") { if let url = KeyFilePanel.choose() { keyfileURL = url } }
            Button("Create\u{2026}") {
                do { if let url = try KeyFilePanel.createNew() { keyfileURL = url; error = nil } }
                catch { self.error = VaultSession.message(for: error) }
            }
        }
        .disabled(isWorking)
    }

    private func change() async {
        isWorking = true
        error = nil
        if let message = await session.changeCredentials(password: password, keyfileURL: keyfileURL) {
            error = message
            isWorking = false
        } else {
            dismiss()
        }
    }
}
