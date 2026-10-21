import AppKit
import SwiftUI
import UniformTypeIdentifiers

struct UnlockView: View {
    @Environment(VaultSession.self) private var session
    @State private var password = ""
    @State private var keyfileURL: URL?
    // importTarget is only ever set when presenting and never cleared, so the
    // completion handler does not depend on the order SwiftUI resets isImporting.
    @State private var isImporting = false
    @State private var importTarget: ImportTarget = .database
    /// Set while creating a new database: the file chosen in the save panel.
    @State private var newFileURL: URL?
    @State private var confirmPassword = ""

    private enum ImportTarget { case database, keyfile }

    private var isUnlocking: Bool { session.state == .unlocking }
    private var isCreating: Bool { newFileURL != nil }
    private var passwordsMismatch: Bool { !confirmPassword.isEmpty && confirmPassword != password }
    private var canSubmit: Bool {
        guard !isUnlocking else { return false }
        return isCreating ? !password.isEmpty && password == confirmPassword : session.fileURL != nil
    }

    var body: some View {
        VStack(spacing: 20) {
            Image(systemName: "lock.shield.fill")
                .font(.system(size: 52))
                .foregroundStyle(.tint)
                .symbolRenderingMode(.hierarchical)
            Text("Weakbox").font(.largeTitle.weight(.semibold))

            VStack(spacing: 12) {
                if let newFileURL {
                    fileRow(icon: "doc.badge.plus", title: newFileURL.lastPathComponent, isPlaceholder: false) {
                        chooseNewFile()
                    }
                } else {
                    fileRow(
                        icon: "doc.fill",
                        title: session.fileURL?.lastPathComponent ?? "Choose database…",
                        isPlaceholder: session.fileURL == nil
                    ) { choose(.database) }
                }

                SecureField(isCreating ? "New master password" : "Master password", text: $password)
                    .textFieldStyle(.roundedBorder)
                    .controlSize(.large)
                    .onSubmit(submit)

                if isCreating {
                    SecureField("Repeat master password", text: $confirmPassword)
                        .textFieldStyle(.roundedBorder)
                        .controlSize(.large)
                        .onSubmit(submit)
                }

                HStack {
                    fileRow(
                        icon: "key.fill",
                        title: keyfileURL?.lastPathComponent ?? "Key file (optional)",
                        isPlaceholder: keyfileURL == nil
                    ) { choose(.keyfile) }
                    if keyfileURL != nil {
                        Button { keyfileURL = nil } label: { Image(systemName: "xmark.circle.fill") }
                            .buttonStyle(.plain)
                            .foregroundStyle(.secondary)
                            .help("Remove key file")
                    }
                }
            }

            if passwordsMismatch {
                Label("The passwords do not match.", systemImage: "exclamationmark.triangle.fill")
                    .foregroundStyle(.red)
                    .font(.callout)
            } else if let message = session.errorMessage {
                Label(message, systemImage: "exclamationmark.triangle.fill")
                    .foregroundStyle(.red)
                    .font(.callout)
            }

            Button(action: submit) {
                if isUnlocking {
                    ProgressView().controlSize(.small).frame(maxWidth: .infinity)
                } else {
                    Text(isCreating ? "Create Database" : "Unlock").frame(maxWidth: .infinity)
                }
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.large)
            .keyboardShortcut(.defaultAction)
            .disabled(!canSubmit)

            Button(isCreating ? "Open Existing Database Instead" : "New Database…") {
                if isCreating { leaveCreate() } else { chooseNewFile() }
            }
            .buttonStyle(.link)
            .disabled(isUnlocking)
        }
        .frame(width: 320)
        .padding(40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(.background)
        .fileImporter(
            isPresented: $isImporting,
            allowedContentTypes: [.data]
        ) { result in
            guard case .success(let url) = result else { return }
            switch importTarget {
            case .database: session.fileURL = url
            case .keyfile: keyfileURL = url
            }
        }
        .onChange(of: session.openRequested, initial: true) {
            if session.openRequested {
                session.openRequested = false
                leaveCreate()
                choose(.database)
            }
        }
        .onChange(of: session.createRequested, initial: true) {
            if session.createRequested {
                session.createRequested = false
                chooseNewFile()
            }
        }
        .onChange(of: session.state) {
            if session.state == .locked && session.errorMessage == nil { password = "" }
        }
    }

    private func fileRow(icon: String, title: String, isPlaceholder: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Label(title, systemImage: icon)
                .foregroundStyle(isPlaceholder ? .secondary : .primary)
                .lineLimit(1)
                .truncationMode(.middle)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .controlSize(.large)
    }

    private func choose(_ target: ImportTarget) {
        importTarget = target
        isImporting = true
    }

    /// Save panel for the new database; it asks before replacing an existing file.
    private func chooseNewFile() {
        let panel = NSSavePanel()
        panel.title = "New Database"
        // No allowedContentTypes: .kdbx is only a dynamic UTType here, and the panel would append
        // it a second time ("Passwords.kdbx.kdbx").
        panel.nameFieldStringValue = "Passwords.kdbx"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        newFileURL = url
        session.errorMessage = nil
    }

    private func leaveCreate() {
        newFileURL = nil
        confirmPassword = ""
    }

    private func submit() {
        guard canSubmit else { return }
        let pw = password
        let key = keyfileURL
        let newURL = newFileURL
        Task {
            if let newURL {
                await session.create(fileURL: newURL, password: pw, keyfileURL: key)
            } else if let url = session.fileURL {
                await session.unlock(fileURL: url, password: pw, keyfileURL: key)
            }
            if session.state == .unlocked {
                password = ""
                leaveCreate()
            }
        }
    }
}
