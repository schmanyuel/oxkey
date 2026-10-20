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

    private enum ImportTarget { case database, keyfile }

    private var isUnlocking: Bool { session.state == .unlocking }

    var body: some View {
        VStack(spacing: 20) {
            Image(systemName: "lock.shield.fill")
                .font(.system(size: 52))
                .foregroundStyle(.tint)
                .symbolRenderingMode(.hierarchical)
            Text("Weakbox").font(.largeTitle.weight(.semibold))

            VStack(spacing: 12) {
                fileRow(
                    icon: "doc.fill",
                    title: session.fileURL?.lastPathComponent ?? "Choose database…",
                    isPlaceholder: session.fileURL == nil
                ) { choose(.database) }

                SecureField("Master password", text: $password)
                    .textFieldStyle(.roundedBorder)
                    .controlSize(.large)
                    .onSubmit(unlock)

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

            if let message = session.errorMessage {
                Label(message, systemImage: "exclamationmark.triangle.fill")
                    .foregroundStyle(.red)
                    .font(.callout)
            }

            Button(action: unlock) {
                if isUnlocking {
                    ProgressView().controlSize(.small).frame(maxWidth: .infinity)
                } else {
                    Text("Unlock").frame(maxWidth: .infinity)
                }
            }
            .buttonStyle(.borderedProminent)
            .controlSize(.large)
            .keyboardShortcut(.defaultAction)
            .disabled(session.fileURL == nil || isUnlocking)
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
                choose(.database)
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

    private func unlock() {
        guard let url = session.fileURL, !isUnlocking else { return }
        let pw = password
        let key = keyfileURL
        Task {
            await session.unlock(fileURL: url, password: pw, keyfileURL: key)
            if session.state == .unlocked { password = "" }
        }
    }
}
