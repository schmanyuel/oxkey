import SwiftUI
import WeakboxKit

/// Sheet for creating or editing an entry. Custom fields and attachments are kept by the core.
struct EntryEditorView: View {
    let request: EditorRequest
    @Environment(VaultSession.self) private var session
    @Environment(\.dismiss) private var dismiss

    @State private var title: String
    @State private var username: String
    @State private var password: String
    @State private var url: String
    @State private var notes: String
    @State private var revealed = false
    @State private var showGenerator = false
    @State private var error: String?

    init(request: EditorRequest) {
        self.request = request
        let e = request.entry
        _title = State(initialValue: e?.title ?? "")
        _username = State(initialValue: e?.username ?? "")
        _password = State(initialValue: e?.password ?? "")
        _url = State(initialValue: e?.url ?? "")
        _notes = State(initialValue: e?.notes ?? "")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(request.entry == nil ? "New Entry" : "Edit Entry").font(.title2.weight(.semibold))

            Form {
                TextField("Title", text: $title)
                TextField("Username", text: $username)
                HStack {
                    Group {
                        if revealed {
                            TextField("Password", text: $password).font(.body.monospaced())
                        } else {
                            SecureField("Password", text: $password)
                        }
                    }
                    Button { revealed.toggle() } label: { Image(systemName: revealed ? "eye.slash" : "eye") }
                        .buttonStyle(.borderless)
                        .help(revealed ? "Hide" : "Reveal")
                    Button { showGenerator = true } label: { Image(systemName: "wand.and.stars") }
                        .buttonStyle(.borderless)
                        .help("Generate Password")
                        .popover(isPresented: $showGenerator, arrowEdge: .trailing) {
                            PasswordGeneratorView { generated in
                                password = generated
                                revealed = true
                                showGenerator = false
                            }
                        }
                }
                TextField("URL", text: $url)
                LabeledContent("Notes") {
                    TextEditor(text: $notes)
                        .font(.body)
                        .frame(height: 90)
                        .overlay(RoundedRectangle(cornerRadius: 5).stroke(.separator))
                }
            }

            if let error {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.red).font(.callout)
            }

            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Done", action: save).keyboardShortcut(.defaultAction)
            }
        }
        .padding(24)
        .frame(width: 440)
    }

    private func save() {
        let draft = EntryDraft(id: request.entry?.id, title: title, username: username, password: password, url: url, notes: notes)
        do {
            _ = try session.saveEntry(groupId: request.groupId, draft: draft)
            dismiss()
        } catch {
            self.error = VaultSession.message(for: error)
        }
    }
}
