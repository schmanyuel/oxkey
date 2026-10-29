import AppKit
import SwiftUI
import UniformTypeIdentifiers

struct UnlockView: View {
    @Environment(VaultSession.self) private var session
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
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
    /// Bumped on every new error message: shakes the password field.
    @State private var shakes = 0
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
    /// The round Touch ID button is the main control; it replaces the "next time" checkbox.
    private var showsTouchIDButton: Bool { hasTouchID && !isCreating && session.fileURL != nil }

    private var title: String {
        if isCreating { return "New Database" }
        return session.fileURL?.deletingPathExtension().lastPathComponent ?? "Oxkey"
    }

    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 24)
            column
            Spacer(minLength: 24)
            bottomLinks.padding(.bottom, 20)
        }
        .padding(.horizontal, 24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(HorizonBackground())
        // a brand surface, dark in light mode too; WindowGuard darkens the titlebar to match
        .environment(\.colorScheme, .dark)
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
        .task {
            await session.offerTouchIDAtLaunch()
            // back from a cancelled launch prompt: typing the password needs no click or Tab
            focus = .password
        }
        .onAppear { focus = .password }
        .onChange(of: session.fileURL, initial: true) { refreshTouchID() }
        .onChange(of: newFileURL) { refreshTouchID() }
        .onChange(of: session.state) {
            // Touch ID may have been set up or removed by the last unlock
            if session.state == .locked { refreshTouchID() }
            if session.state == .locked && session.errorMessage == nil { password = "" }
            if session.state == .locked { focus = .password }
        }
        .onChange(of: session.errorMessage) {
            if session.errorMessage != nil && !reduceMotion { shakes += 1 }
        }
    }

    private var column: some View {
        VStack(spacing: 0) {
            Text(title)
                .font(.system(size: 28, weight: .bold))
                .lineLimit(1)
                .truncationMode(.middle)
            chip.padding(.top, 10)

            if showsTouchIDButton, let url = session.fileURL {
                touchIDButton(url).padding(.top, 28)
                orDivider.padding(.vertical, 20)
            } else {
                Spacer().frame(height: 28)
            }

            VStack(spacing: 10) {
                passwordField(
                    isCreating ? "New master password" : "Master password",
                    text: $password, field: .password, submits: !isCreating
                )
                if isCreating {
                    passwordField("Repeat master password", text: $confirmPassword, field: .confirm, submits: true)
                }
            }
            .keyframeAnimator(initialValue: 0.0, trigger: shakes) { content, x in
                content.offset(x: x)
            } keyframes: { _ in
                KeyframeTrack {
                    LinearKeyframe(-8.0, duration: 0.07)
                    LinearKeyframe(8.0, duration: 0.07)
                    LinearKeyframe(-5.0, duration: 0.07)
                    LinearKeyframe(5.0, duration: 0.07)
                    LinearKeyframe(0.0, duration: 0.07)
                }
            }

            if TouchIDStore.isAvailable && !showsTouchIDButton {
                Toggle("Unlock with Touch ID next time", isOn: $rememberTouchID)
                    .toggleStyle(.checkbox)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 12)
            }

            if passwordsMismatch {
                errorLabel("The passwords do not match.")
            } else if let message = session.errorMessage {
                errorLabel(message)
            }
        }
        .frame(width: 280)
    }

    /// The chosen file; opens the database chooser (in create mode the save panel again).
    private var chip: some View {
        Button {
            if isCreating { chooseNewFile() } else { choose(.database) }
        } label: {
            Group {
                if let name = (newFileURL ?? session.fileURL)?.lastPathComponent {
                    Text("\(name) · Change")
                } else {
                    Text("Choose Database…")
                }
            }
            .font(.caption)
            .lineLimit(1)
            .truncationMode(.middle)
            .padding(.horizontal, 10)
            .padding(.vertical, 4)
            .background(.white.opacity(0.08), in: Capsule())
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .disabled(isUnlocking)
    }

    private func touchIDButton(_ url: URL) -> some View {
        VStack(spacing: 8) {
            Button {
                Task { await session.unlockWithTouchID(fileURL: url) }
            } label: {
                Image(systemName: "touchid")
                    .font(.system(size: 28))
                    .foregroundStyle(Color.accentColor)
                    .frame(width: 56, height: 56)
                    .background(.white.opacity(0.07), in: Circle())
                    .overlay(Circle().strokeBorder(.white.opacity(0.18), lineWidth: 1))
                    // a shadow takes the opacity of what casts it: the halo needs an opaque circle
                    .background(
                        Circle()
                            .fill(HorizonBackground.base)
                            .shadow(color: HorizonBackground.glow.opacity(0.25), radius: 14)
                    )
                    .contentShape(Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Unlock with Touch ID")
            .disabled(isUnlocking)
            // the "next time" checkbox is hidden while this button shows: the way to turn Touch ID off
            .contextMenu {
                Button("Forget Touch ID for This Database") {
                    session.forgetTouchID(for: url)
                    refreshTouchID()
                }
            }
            Text("Unlock with Touch ID")
                .font(.callout)
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
        }
    }

    private var orDivider: some View {
        HStack(spacing: 10) {
            Rectangle().fill(.white.opacity(0.12)).frame(height: 1)
            Text("or").font(.caption).foregroundStyle(.secondary)
            Rectangle().fill(.white.opacity(0.12)).frame(height: 1)
        }
        .frame(width: 220)
    }

    /// `submits`: the last field carries the arrow button (Return works in every field).
    private func passwordField(_ prompt: String, text: Binding<String>, field: Field, submits: Bool) -> some View {
        HStack(spacing: 6) {
            SecureField(prompt, text: text)
                .textFieldStyle(.plain)
                .focused($focus, equals: field)
                .onSubmit(submit)
            if submits { submitButton }
        }
        .padding(.leading, 12)
        .padding(.trailing, 5)
        .frame(height: 36)
        .background(.white.opacity(0.07), in: RoundedRectangle(cornerRadius: 10))
        .overlay {
            RoundedRectangle(cornerRadius: 10)
                .strokeBorder(focus == field ? Color.accentColor : .white.opacity(0.14), lineWidth: focus == field ? 2 : 1)
        }
    }

    private var submitButton: some View {
        Button(action: submit) {
            Group {
                if isUnlocking {
                    ProgressView().controlSize(.small)
                } else {
                    Image(systemName: "arrow.right").font(.system(size: 13, weight: .semibold))
                }
            }
            .foregroundStyle(.white)
            .frame(width: 26, height: 26)
            .background(Color.accentColor, in: RoundedRectangle(cornerRadius: 6))
            .contentShape(RoundedRectangle(cornerRadius: 6))
        }
        .buttonStyle(.plain)
        .keyboardShortcut(.defaultAction)
        .disabled(!canSubmit)
        .opacity(canSubmit || isUnlocking ? 1 : 0.4)
        .accessibilityLabel(isCreating ? "Create Database" : "Unlock")
    }

    private func errorLabel(_ message: String) -> some View {
        Label(message, systemImage: "exclamationmark.triangle.fill")
            .foregroundStyle(.red)
            .font(.callout)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.top, 12)
    }

    private var bottomLinks: some View {
        HStack(spacing: 6) {
            if let keyfileURL {
                Button(keyfileURL.lastPathComponent) { choose(.keyfile) }
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .frame(maxWidth: 160)
                Button { self.keyfileURL = nil } label: { Image(systemName: "xmark.circle.fill") }
                    .help("Remove key file")
                    .accessibilityLabel("Remove key file")
            } else {
                Button("Key File…") { choose(.keyfile) }
            }
            Text("·").accessibilityHidden(true)
            Button(isCreating ? "Open Existing Database Instead" : "New Database…") {
                if isCreating { leaveCreate() } else { chooseNewFile() }
            }
            .disabled(isUnlocking)
        }
        .buttonStyle(.plain)
        .font(.caption)
        .foregroundStyle(.secondary)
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
        focus = .password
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

/// "Horizont": near-black with an orange glow from the top that drifts slowly, and a faint one
/// from the bottom edge. Still with Reduce Motion.
private struct HorizonBackground: View {
    static let base = Color(red: 0x0E / 255, green: 0x0E / 255, blue: 0x10 / 255)
    static let glow = Color(red: 0xF0 / 255, green: 0x8A / 255, blue: 0x4B / 255)

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var drift = false

    var body: some View {
        GeometryReader { proxy in
            let width = proxy.size.width
            Self.base
                .overlay {
                    RadialGradient(
                        colors: [Self.glow.opacity(0.10), .clear],
                        center: UnitPoint(x: 0.5, y: 1.1), startRadius: 0, endRadius: width * 0.6
                    )
                }
                .overlay {
                    // wider than the window so the edges stay out of sight while it drifts
                    RadialGradient(
                        colors: [Self.glow.opacity(0.30), .clear],
                        center: .top, startRadius: 0, endRadius: width * 0.6
                    )
                    .frame(width: width * 1.2)
                    .offset(x: reduceMotion ? 0 : (drift ? 0.04 : -0.04) * width)
                }
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
        .onAppear {
            withAnimation(.easeInOut(duration: 10).repeatForever(autoreverses: true)) { drift = true }
        }
    }
}
