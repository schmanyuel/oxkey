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
    /// Touch ID is set up for the chosen database.
    @State private var hasTouchID = false
    /// Checkbox: store the credentials for Touch ID after unlocking (or creating).
    @State private var rememberTouchID = false
    @FocusState private var focus: Field?

    private enum Field { case password, confirm }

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
            Image(nsImage: NSApp.applicationIconImage)
                .resizable()
                .frame(width: 88, height: 88)
                .accessibilityHidden(true)
            Text("Oxkey").font(.largeTitle.weight(.semibold))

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

                passwordField(isCreating ? "New master password" : "Master password", text: $password, field: .password)

                if isCreating {
                    passwordField("Repeat master password", text: $confirmPassword, field: .confirm)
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

            if TouchIDStore.isAvailable {
                Toggle("Unlock with Touch ID next time", isOn: $rememberTouchID)
                    .toggleStyle(.checkbox)
                    .frame(maxWidth: .infinity, alignment: .leading)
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

            if hasTouchID && !isCreating, let url = session.fileURL {
                Button {
                    Task { await session.unlockWithTouchID(fileURL: url) }
                } label: {
                    Label("Unlock with Touch ID", systemImage: "touchid").frame(maxWidth: .infinity)
                }
                .controlSize(.large)
                .disabled(isUnlocking)
            }

            Button(isCreating ? "Open Existing Database Instead" : "New Database…") {
                if isCreating { leaveCreate() } else { chooseNewFile() }
            }
            // a link in the app's accent; .link always draws the system link blue
            .buttonStyle(.borderless)
            .foregroundStyle(Color.accentColor)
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
        .task { await session.offerTouchIDAtLaunch() }
        .onAppear { focus = .password }
        .onChange(of: session.fileURL, initial: true) { refreshTouchID() }
        .onChange(of: newFileURL) { refreshTouchID() }
        .onChange(of: session.state) {
            // Touch ID may have been set up or removed by the last unlock
            if session.state == .locked { refreshTouchID() }
            if session.state == .locked && session.errorMessage == nil { password = "" }
            if session.state == .locked { focus = .password }
        }
    }

    private func fileRow(icon: String, title: String, isPlaceholder: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            FieldBox(icon: icon, isFocused: false) {
                Text(title)
                    .foregroundStyle(isPlaceholder ? .secondary : .primary)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Spacer(minLength: 0)
                Image(systemName: "chevron.up.chevron.down").font(.caption).foregroundStyle(.secondary)
            }
        }
        .buttonStyle(.plain)
    }

    private func passwordField(_ prompt: String, text: Binding<String>, field: Field) -> some View {
        FieldBox(icon: "lock.fill", isFocused: focus == field) {
            SecureField(prompt, text: text)
                .textFieldStyle(.plain)
                .focused($focus, equals: field)
                .onSubmit(submit)
        }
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

    private func refreshTouchID() {
        hasTouchID = newFileURL == nil && session.fileURL.map(session.hasTouchID(for:)) == true
        rememberTouchID = hasTouchID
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
        // without Touch ID hardware the checkbox is hidden: leave stored credentials alone
        let remember: Bool? = TouchIDStore.isAvailable ? rememberTouchID : nil
        Task {
            if let newURL {
                await session.create(fileURL: newURL, password: pw, keyfileURL: key, rememberTouchID: remember ?? false)
            } else if let url = session.fileURL {
                await session.unlock(fileURL: url, password: pw, keyfileURL: key, rememberTouchID: remember)
            }
            if session.state == .unlocked {
                password = ""
                leaveCreate()
            }
        }
    }
}

/// The unlock screen's one field shape: database, password and key file look alike.
private struct FieldBox<Content: View>: View {
    let icon: String
    let isFocused: Bool
    @ViewBuilder let content: Content

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: icon)
                .foregroundStyle(.secondary)
                .frame(width: 16)
            content
        }
        .padding(.horizontal, 10)
        .frame(height: 32)
        .background(Color(nsColor: .controlBackgroundColor), in: RoundedRectangle(cornerRadius: 8))
        .overlay {
            RoundedRectangle(cornerRadius: 8)
                .strokeBorder(isFocused ? Color.accentColor : Color(nsColor: .separatorColor), lineWidth: isFocused ? 2 : 1)
        }
        .contentShape(RoundedRectangle(cornerRadius: 8))
    }
}
