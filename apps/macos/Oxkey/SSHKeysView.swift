import AppKit
import OxkeyKit
import SwiftUI
import UniformTypeIdentifiers

/// Opens the add sheet; `entryId` preselects the entry (nil: the user picks one).
struct AddSSHKeyRequest: Identifiable {
    let id = UUID()
    var entryId: String?
}

/// "SSH Keys…": every entry that holds an SSH key, the switch for the agent and how to use it.
struct SSHKeysView: View {
    @Environment(VaultSession.self) private var session
    @Environment(\.dismiss) private var dismiss
    @AppStorage(Preferences.sshAgent) private var agentOn = false
    @State private var toRemove: SshKeyInfo?
    @State private var copied = false
    @State private var search = ""
    /// Shown from this sheet: a sheet cannot open a second one from the window behind it.
    @State private var adding: AddSSHKeyRequest?

    private static let configLine = SSHConfig.line

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            content
            Divider()
            usage
            Divider()
            HStack {
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
            }
            .padding(12)
        }
        .frame(width: 520, height: 600)
        .sheet(item: $adding) { AddSSHKeyView(request: $0).sheetAppearance() }
        .confirmationDialog(
            "Remove the SSH key from \u{201C}\(toRemove?.title ?? "")\u{201D}?",
            isPresented: Binding(get: { toRemove != nil }, set: { if !$0 { toRemove = nil } }),
            presenting: toRemove
        ) { key in
            Button("Remove", role: .destructive) {
                do { try session.removeSSHKey(entryId: key.entryId) } catch { session.report(error) }
            }
        } message: { _ in
            Text("The key stays in the entry's history. Keep a copy of the file if you still need it.")
        }
    }

    private var header: some View {
        HStack(alignment: .firstTextBaseline) {
            Text("SSH Keys").font(.title2.weight(.semibold))
            Spacer()
            Button("Add SSH Key\u{2026}") { adding = AddSSHKeyRequest() }
        }
        .padding(16)
    }

    @ViewBuilder private var content: some View {
        if session.sshKeys.isEmpty {
            ContentUnavailableView {
                Label("No SSH Keys", systemImage: "key.horizontal")
            } description: {
                Text("Store a private key on an entry and ssh can use it while this database is unlocked. The key stays encrypted in your database.")
            } actions: {
                Button("Add SSH Key\u{2026}") { adding = AddSSHKeyRequest() }
            }
        } else {
            List(shownKeys, id: \.entryId) { row($0) }
                .scrollContentBackground(.hidden)
                .searchable(text: $search, prompt: "Search title or fingerprint")
                .overlay { if shownKeys.isEmpty { ContentUnavailableView.search(text: search) } }
        }
    }

    private var shownKeys: [SshKeyInfo] {
        guard !search.isEmpty else { return session.sshKeys }
        return session.sshKeys.filter {
            $0.title.localizedStandardContains(search) || $0.fingerprint.localizedCaseInsensitiveContains(search)
        }
    }

    private func row(_ key: SshKeyInfo) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Button {
                        session.show(entryId: key.entryId)
                        dismiss()
                    } label: {
                        Text(key.title).fontWeight(.medium)
                    }
                    .buttonStyle(.plain)
                    .help("Show the entry")
                    Text("\(Self.name(of: key.algorithm))\(key.encrypted ? " \u{00B7} passphrase" : "")")
                        .font(.caption).foregroundStyle(.secondary)
                    Text(key.fingerprint)
                        .font(.caption.monospaced()).foregroundStyle(.secondary)
                        .lineLimit(1).truncationMode(.middle).textSelection(.enabled)
                }
                Spacer()
                Button { copyPublicKey(key) } label: { Image(systemName: "doc.on.doc") }
                    .buttonStyle(.borderless)
                    .help("Copy the public key (for authorized_keys or GitHub)")
                    .accessibilityLabel("Copy public key of \(key.title)")
                Button { toRemove = key } label: { Image(systemName: "trash") }
                    .buttonStyle(.borderless)
                    .help("Remove the key from the entry")
                    .accessibilityLabel("Remove SSH key of \(key.title)")
            }
            HStack(spacing: 18) {
                Toggle("Offer to ssh", isOn: binding(key, \.allowUse))
                Toggle("Ask Touch ID every time", isOn: binding(key, \.confirm))
                    .disabled(!key.allowUse)
            }
            .toggleStyle(.checkbox)
            .font(.callout)
        }
        .padding(.vertical, 4)
    }

    private var usage: some View {
        VStack(alignment: .leading, spacing: 8) {
            Toggle("Use these keys with ssh (SSH agent)", isOn: $agentOn)
            if agentOn {
                Text("Add this to ~/.ssh/config (the button backs the file up first), then run ssh as usual. Keys are only offered while this database is unlocked.")
                    .font(.caption).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                HStack(alignment: .top) {
                    Text(Self.configLine.trimmingCharacters(in: .newlines))
                        .font(.callout.monospaced()).textSelection(.enabled)
                    Spacer()
                    Button(copied ? "Copied" : "Copy") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(Self.configLine, forType: .string)
                        copied = true
                    }
                }
                .padding(10)
                .background(HorizonBackground.card, in: RoundedRectangle(cornerRadius: 8))
                SSHConfigButton()
            } else {
                Text("Off: ssh cannot see these keys. Turn it on, then follow the one step shown here.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
    }

    private func binding(_ key: SshKeyInfo, _ path: KeyPath<SshKeyInfo, Bool>) -> Binding<Bool> {
        Binding {
            key[keyPath: path]
        } set: { value in
            let allow = path == \SshKeyInfo.allowUse ? value : key.allowUse
            let confirm = path == \SshKeyInfo.confirm ? value : key.confirm
            do { try session.setSSHKeyOptions(entryId: key.entryId, allowUse: allow, confirm: confirm) } catch { session.report(error) }
        }
    }

    private func copyPublicKey(_ key: SshKeyInfo) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(key.publicKey + "\n", forType: .string)
    }

    static func name(of algorithm: String) -> String {
        switch algorithm {
        case "ssh-ed25519": "Ed25519"
        case "ssh-rsa": "RSA"
        case let a where a.hasPrefix("ecdsa-"): "ECDSA"
        default: algorithm
        }
    }
}

/// Picks an entry and a private key file and stores the key on the entry.
struct AddSSHKeyView: View {
    let request: AddSSHKeyRequest
    @Environment(VaultSession.self) private var session
    @Environment(\.dismiss) private var dismiss
    @State private var entryId: String
    @State private var file: URL?
    @State private var confirm = false
    @State private var importing = false
    @State private var error: String?
    @State private var query = ""

    private var matches: [EntrySummary] {
        let all = session.allEntries
        guard !query.isEmpty else { return all }
        return all.filter { [$0.title, $0.username, $0.url].contains { $0.localizedStandardContains(query) } }
    }

    init(request: AddSSHKeyRequest) {
        self.request = request
        _entryId = State(initialValue: request.entryId ?? "")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Add SSH Key").font(.title2.weight(.semibold))
            Form {
                if let preset = session.allEntries.first(where: { $0.id == request.entryId }) {
                    LabeledContent("Entry") { Text(preset.title) }
                } else {
                    VStack(alignment: .leading, spacing: 6) {
                        TextField("Entry", text: $query, prompt: Text("Search title, user or URL"))
                        List(matches, id: \.id, selection: $entryId) { entry in
                            VStack(alignment: .leading, spacing: 0) {
                                Text(entry.title)
                                if !entry.username.isEmpty {
                                    Text(entry.username).font(.caption).foregroundStyle(.secondary)
                                }
                            }
                            .tag(entry.id)
                        }
                        .frame(height: 140)
                    }
                }
                LabeledContent("Private key") {
                    Button(file?.lastPathComponent ?? "Choose File\u{2026}") { importing = true }
                }
                Toggle("Ask Touch ID every time the key is used", isOn: $confirm)
            }
            .formStyle(.columns)
            Text("Choose the private key (for example ~/.ssh/id_ed25519), not the .pub file. If it has a passphrase, enter it as this entry's password first. Oxkey keeps the key in the entry and ssh never sees the file.")
                .font(.caption).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            if let error {
                Label(error, systemImage: "exclamationmark.triangle.fill")
                    .font(.callout).foregroundStyle(.red)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Add Key") { add() }
                    .keyboardShortcut(.defaultAction)
                    .disabled(entryId.isEmpty || file == nil)
            }
        }
        .padding(20)
        .frame(width: 460)
        .fileImporter(isPresented: $importing, allowedContentTypes: [.item]) { result in
            if let url = try? result.get() {
                file = url
                error = nil
            }
        }
    }

    private func add() {
        guard let file else { return }
        do {
            try session.addSSHKey(entryId: entryId, file: file, confirm: confirm)
            dismiss()
        } catch {
            self.error = VaultSession.message(for: error)
        }
    }
}
