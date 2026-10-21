import SwiftUI
import WeakboxKit

/// Sheet for creating or editing an entry. Attachments are kept by the core.
struct EntryEditorView: View {
    let request: EditorRequest
    @Environment(VaultSession.self) private var session
    @Environment(\.dismiss) private var dismiss

    @State private var title: String
    @State private var username: String
    @State private var password: String
    @State private var url: String
    @State private var notes: String
    @State private var customFields: [FieldDraft]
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
        _customFields = State(initialValue: (e?.customFields ?? []).map {
            FieldDraft(key: $0.key, value: $0.value, protected: $0.protected)
        })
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
                Section("Custom Fields") {
                    ForEach($customFields) { $field in
                        CustomFieldRow(field: $field) {
                            customFields.removeAll { $0.id == field.id }
                        }
                    }
                    Button {
                        customFields.append(FieldDraft(key: "", value: "", protected: false))
                    } label: {
                        Label("Add Field", systemImage: "plus")
                    }
                    .buttonStyle(.borderless)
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
        // rows left completely empty are dropped; names lose surrounding spaces
        let custom = customFields
            .map { CustomField(key: $0.key.trimmingCharacters(in: .whitespaces), value: $0.value, protected: $0.protected) }
            .filter { !$0.key.isEmpty || !$0.value.isEmpty }
        let draft = EntryDraft(id: request.entry?.id, title: title, username: username, password: password,
                               url: url, notes: notes, customFields: custom)
        do {
            _ = try session.saveEntry(groupId: request.groupId, draft: draft)
            dismiss()
        } catch {
            self.error = VaultSession.message(for: error)
        }
    }
}

private struct FieldDraft: Identifiable {
    let id = UUID()
    var key: String
    var value: String
    var protected: Bool
}

/// Name, value, protect toggle and remove button. Protected values are hidden until revealed.
private struct CustomFieldRow: View {
    @Binding var field: FieldDraft
    let remove: () -> Void

    @State private var revealed = false

    var body: some View {
        HStack {
            TextField("Name", text: $field.key)
                .frame(width: 110)
            Group {
                if field.protected && !revealed {
                    SecureField("Value", text: $field.value)
                } else {
                    TextField("Value", text: $field.value)
                }
            }
            if field.protected {
                Button { revealed.toggle() } label: { Image(systemName: revealed ? "eye.slash" : "eye") }
                    .help(revealed ? "Hide" : "Reveal")
            }
            Button { field.protected.toggle() } label: {
                Image(systemName: field.protected ? "lock.fill" : "lock.open")
            }
            .help(field.protected ? "Protected: hidden until revealed, here and in other KeePass apps. Click to unprotect." : "Protect")
            Button(action: remove) { Image(systemName: "minus.circle") }
                .help("Remove Field")
        }
        .labelsHidden()
        .buttonStyle(.borderless)
    }
}
