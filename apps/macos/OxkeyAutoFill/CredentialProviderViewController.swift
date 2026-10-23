import AuthenticationServices
import OxkeyKit
import SwiftUI

/// Entry point of the AutoFill extension. Every request unlocks the database shared by the app
/// (Touch ID or master password); nothing stays unlocked between requests.
final class CredentialProviderViewController: ASCredentialProviderViewController {
    private let model = AutoFillModel()

    override func loadView() {
        model.finish = { [weak self] credential in
            guard let context = self?.extensionContext else { return }
            if let credential {
                context.completeRequest(withSelectedCredential: credential, completionHandler: nil)
            } else {
                context.cancelRequest(withError: NSError(
                    domain: ASExtensionErrorDomain, code: ASExtensionError.userCanceled.rawValue))
            }
        }
        view = NSHostingView(rootView: AutoFillView(model: model))
    }

    /// The user picked Oxkey for a login form: show the entries for these websites.
    override func prepareCredentialList(for serviceIdentifiers: [ASCredentialServiceIdentifier]) {
        model.serviceURLs = serviceIdentifiers.map(\.identifier)
    }

    /// The user picked one of Oxkey's suggestions: fill that entry right after unlocking.
    override func prepareInterfaceToProvideCredential(for credentialRequest: any ASCredentialRequest) {
        let identity = credentialRequest.credentialIdentity
        model.serviceURLs = [identity.serviceIdentifier.identifier]
        model.entryToFill = identity.recordIdentifier
    }

    /// The database is never unlocked here without the user, so the system shows the UI instead.
    override func provideCredentialWithoutUserInteraction(for credentialRequest: any ASCredentialRequest) {
        extensionContext.cancelRequest(withError: NSError(
            domain: ASExtensionErrorDomain, code: ASExtensionError.userInteractionRequired.rawValue))
    }
}

@MainActor @Observable
final class AutoFillModel {
    enum State { case unavailable, locked, unlocking, unlocked }

    private(set) var state: State
    var errorMessage: String?
    var query = ""
    /// Web addresses or domains of the login form.
    var serviceURLs: [String] = []
    /// Set when the user chose a suggestion: filled as soon as the database is open.
    var entryToFill: String?
    /// Completes (credential) or cancels (nil) the request.
    @ObservationIgnored var finish: (ASPasswordCredential?) -> Void = { _ in }

    @ObservationIgnored private let shared: (database: Data, source: URL)?
    @ObservationIgnored private let touchID = TouchIDStore()
    private var vault: Vault?

    init() {
        shared = AutoFillShare().load()
        state = shared == nil ? .unavailable : .locked
    }

    var databaseName: String {
        shared?.source.deletingPathExtension().lastPathComponent ?? "Oxkey"
    }

    var canUseTouchID: Bool {
        guard let shared else { return false }
        return TouchIDStore.isAvailable && touchID.hasCredential(for: shared.source)
    }

    /// Search results while searching, otherwise the entries for the login form's websites.
    var entries: [EntrySummary] {
        guard let vault else { return [] }
        let query = query.trimmingCharacters(in: .whitespaces)
        if !query.isEmpty { return vault.search(query: query) }
        var seen = Set<String>()
        return serviceURLs.flatMap { vault.entriesForUrl(url: $0) }.filter { seen.insert($0.id).inserted }
    }

    func unlockWithTouchID() async {
        guard let shared, state == .locked else { return }
        errorMessage = nil
        let store = touchID
        let reason = "fill in a password from \u{201C}\(databaseName)\u{201D}"
        // load() waits for the Touch ID prompt: keep it off the main actor.
        let result = await Task.detached { Result { try store.load(for: shared.source, reason: reason) } }.value
        switch result {
        case .success(let credential) where credential.keyfilePath != nil:
            errorMessage = Self.keyfileMessage
        case .success(let credential):
            await unlock(password: credential.password)
        case .failure(TouchIDStore.Failure.cancelled):
            break
        case .failure:
            errorMessage = "Touch ID is not available. Enter the master password."
        }
    }

    func unlock(password: String) async {
        guard let database = shared?.database, state == .locked else { return }
        errorMessage = nil
        state = .unlocking
        // The KDF is slow: keep it off the main actor.
        let result = await Task.detached {
            Result { try Vault.openBytes(data: database, password: password.isEmpty ? nil : password, keyfile: nil) }
        }.value
        switch result {
        case .success(let vault):
            self.vault = vault
            state = .unlocked
            if let entryToFill { fill(entryToFill) }
        case .failure(VaultError.WrongCredentials):
            state = .locked
            errorMessage = "Wrong password. \(Self.keyfileMessage)"
        case .failure:
            state = .unavailable
        }
    }

    func fill(_ id: String) {
        guard let entry = try? vault?.entry(id: id) else {
            errorMessage = "The entry no longer exists."
            return
        }
        finish(ASPasswordCredential(user: entry.username, password: entry.password))
    }

    func cancel() { finish(nil) }

    private static let keyfileMessage = "Databases that need a key file cannot be used for AutoFill yet."
}

struct AutoFillView: View {
    @Bindable var model: AutoFillModel
    @State private var password = ""
    @State private var selection: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            switch model.state {
            case .unavailable:
                ContentUnavailableView(
                    "No Database",
                    systemImage: "key.slash",
                    description: Text("Open your database in Oxkey, then try again.")
                )
                buttons { EmptyView() }
            case .locked, .unlocking:
                unlock
            case .unlocked:
                list
            }
            if let error = model.errorMessage {
                Text(error).foregroundStyle(.red).fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding()
        .frame(width: 460, height: 380)
    }

    private var unlock: some View {
        Group {
            Text("Unlock \u{201C}\(model.databaseName)\u{201D}").font(.headline)
            SecureField("Master password", text: $password)
                .onSubmit { Task { await model.unlock(password: password) } }
                .disabled(model.state == .unlocking)
            Spacer()
            buttons {
                if model.canUseTouchID {
                    Button("Touch ID", systemImage: "touchid") { Task { await model.unlockWithTouchID() } }
                        .disabled(model.state == .unlocking)
                }
                Button("Unlock") { Task { await model.unlock(password: password) } }
                    .keyboardShortcut(.defaultAction)
                    .disabled(model.state == .unlocking)
            }
        }
        .task { if model.canUseTouchID { await model.unlockWithTouchID() } }
    }

    private var list: some View {
        let entries = model.entries
        return Group {
            TextField("Search all entries", text: $model.query).textFieldStyle(.roundedBorder)
            if entries.isEmpty {
                ContentUnavailableView(
                    model.query.isEmpty ? "No Entries for This Website" : "No Results",
                    systemImage: "magnifyingglass",
                    description: Text(model.query.isEmpty ? "Search to find another entry." : "")
                )
            } else {
                List(entries, id: \.id, selection: $selection) { entry in
                    VStack(alignment: .leading) {
                        Text(entry.title.isEmpty ? "(no title)" : entry.title)
                        Text(entry.username).font(.caption).foregroundStyle(.secondary)
                    }
                }
                .contextMenu(forSelectionType: String.self) { _ in } primaryAction: { ids in
                    if let id = ids.first { model.fill(id) }
                }
            }
            buttons {
                Button("Fill") { selection.map(model.fill) }
                    .keyboardShortcut(.defaultAction)
                    .disabled(selection == nil)
            }
        }
        .onAppear { selection = entries.first?.id }
        .onChange(of: model.query) { selection = model.entries.first?.id }
    }

    private func buttons(@ViewBuilder _ actions: () -> some View) -> some View {
        HStack {
            Spacer()
            Button("Cancel", role: .cancel) { model.cancel() }
                .keyboardShortcut(.cancelAction)
            actions()
        }
    }
}
