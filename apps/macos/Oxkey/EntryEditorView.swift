import SwiftUI
import OxkeyKit

/// Sheet for creating or editing an entry. Attachments are kept by the core.
struct EntryEditorView: View {
    let request: EditorRequest
    @Environment(VaultSession.self) private var session
    @Environment(\.dismiss) private var dismiss

    @State private var title: String
    @State private var username: String
    @State private var password: String
    @State private var url: String
    @State private var extraUrls: [UrlDraft]
    @State private var tags: String
    @State private var notes: String
    @State private var customFields: [FieldDraft]
    /// The TOTP settings fields. Kept out of `customFields`: the One-Time Code row edits them.
    @State private var totpFields: [CustomField]
    @FocusState private var titleFocused: Bool
    @State private var revealed = false
    @State private var showGenerator = false
    @State private var showTotpSetup = false
    @State private var iconChoice: IconChoice?
    @State private var showIconPicker = false
    @State private var error: String?
    /// Where a new entry goes; an existing entry stays in its group.
    @State private var groupId: String

    /// The Tags field as prefilled; only a change is sent, so tags other apps wrote stay untouched.
    private let initialTags: String

    init(request: EditorRequest) {
        self.request = request
        _groupId = State(initialValue: request.groupId)
        let e = request.entry
        initialTags = (e?.tags ?? []).joined(separator: ", ")
        _tags = State(initialValue: initialTags)
        _title = State(initialValue: e?.title ?? "")
        _username = State(initialValue: e?.username ?? "")
        _password = State(initialValue: e?.password ?? "")
        _url = State(initialValue: e?.url ?? "")
        _extraUrls = State(initialValue: (e?.extraUrls ?? []).map { UrlDraft(text: $0) })
        _notes = State(initialValue: e?.notes ?? "")
        let fields = e?.customFields ?? []
        _customFields = State(initialValue: fields.filter { !isTotpField(key: $0.key) && !isExtraUrlKey(key: $0.key) }.map(FieldDraft.init))
        _totpFields = State(initialValue: fields.filter { isTotpField(key: $0.key) })
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 12) {
                iconButton
                Text(request.entry == nil ? "New Entry" : "Edit Entry").font(.title2.weight(.semibold))
            }

            Form {
                TextField("Title", text: $title)
                    .focused($titleFocused)
                if request.entry == nil, let root = session.root {
                    Picker("Group", selection: $groupId) {
                        ForEach(groupChoices(root, depth: 0), id: \.group.id) { choice in
                            Text(String(repeating: "    ", count: choice.depth) + choice.group.name).tag(choice.group.id)
                        }
                    }
                }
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
                LabeledContent("URL") {
                    VStack(alignment: .leading, spacing: 6) {
                        TextField("URL", text: $url).labelsHidden()
                        ForEach($extraUrls) { $extra in
                            HStack {
                                TextField("Additional URL", text: $extra.text, prompt: Text("https:// or androidapp://"))
                                    .labelsHidden()
                                Button { extraUrls.removeAll { $0.id == extra.id } } label: { Image(systemName: "minus.circle") }
                                    .buttonStyle(.borderless)
                                    .help("Remove URL")
                            }
                        }
                        Button { extraUrls.append(UrlDraft(text: "")) } label: { Label("Add URL", systemImage: "plus") }
                            .buttonStyle(.borderless)
                    }
                }
                TextField("Tags", text: $tags, prompt: Text("Comma-separated"))
                LabeledContent("Notes") {
                    TextEditor(text: $notes)
                        .font(.body)
                        .frame(height: 90)
                        .overlay(RoundedRectangle(cornerRadius: 5).stroke(.separator))
                }
                LabeledContent("One-Time Code") {
                    HStack {
                        Text(totpStatus).foregroundStyle(.secondary)
                        Spacer()
                        if !totpFields.isEmpty {
                            Button("Remove") { try? applyTotp("") }
                        }
                        Button(totpFields.isEmpty ? "Set Up\u{2026}" : "Change\u{2026}") { showTotpSetup = true }
                            .popover(isPresented: $showTotpSetup, arrowEdge: .trailing) {
                                TotpSetupView { input in
                                    try applyTotp(input)
                                    showTotpSetup = false
                                }
                            }
                    }
                }
                LabeledContent("Custom Fields") {
                    VStack(alignment: .leading, spacing: 6) {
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
            }

            if let error {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.red).font(.callout)
            }

            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button(request.entry == nil ? "Add Entry" : "Save", action: save).keyboardShortcut(.defaultAction)
            }
        }
        .padding(24)
        .frame(width: 480)
        .onAppear { titleFocused = true }
    }

    private var iconButton: some View {
        Button { showIconPicker = true } label: {
            Group {
                if case .image(let png) = iconChoice, let image = NSImage(data: png) {
                    Image(nsImage: image).resizable().interpolation(.high).scaledToFit().frame(width: 28, height: 28)
                } else {
                    EntryIconView(icon: shownIcon, size: 28, title: title)
                }
            }
            .padding(4)
            .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 8))
        }
        .buttonStyle(.plain)
        .help("Change Icon")
        .accessibilityLabel("Change Icon")
        .popover(isPresented: $showIconPicker, arrowEdge: .bottom) {
            IconPickerView(current: shownIcon, url: url) { choice in
                iconChoice = choice
                showIconPicker = false
            }
        }
    }

    /// The built-in or stored icon to show while no new image is chosen.
    private var shownIcon: EntryIcon {
        if case .builtin(let index) = iconChoice { return .builtin(index: index) }
        return request.entry?.icon ?? .builtin(index: 0)
    }

    /// Custom fields as saved, TOTP settings included: rows left completely empty are dropped,
    /// names lose surrounding spaces.
    private var customFieldList: [CustomField] {
        customFields
            .map { CustomField(key: $0.key.trimmingCharacters(in: .whitespaces), value: $0.value, protected: $0.protected) }
            .filter { !$0.key.isEmpty || !$0.value.isEmpty }
            + totpFields
    }

    private var totpStatus: String {
        switch Result(catching: { try totp(fields: totpFields, unixTime: 0) }) {
        case .success(nil): "Off"
        case .success(let code?): "\(code.code.count) digits, every \(code.period) s"
        case .failure: "Invalid settings"
        }
    }

    /// Sets up TOTP from a secret key or otpauth:// URI; "" removes it.
    private func applyTotp(_ input: String) throws {
        totpFields = try setTotp(fields: totpFields, input: input,
                                 issuer: title.trimmingCharacters(in: .whitespaces),
                                 account: username.trimmingCharacters(in: .whitespaces))
    }

    /// Every group a new entry may go into, depth-first; the recycle bin is left out.
    private func groupChoices(_ g: GroupNode, depth: Int) -> [(group: GroupNode, depth: Int)] {
        [(g, depth)] + g.children.filter { $0.id != session.recycleBinId }.flatMap { groupChoices($0, depth: depth + 1) }
    }

    private func save() {
        let draft = EntryDraft(id: request.entry?.id, title: title, username: username, password: password,
                               url: url, notes: notes, customFields: customFieldList,
                               tags: tags == initialTags ? nil : [tags], extraUrls: extraUrls.map(\.text))
        do {
            let id = try session.saveEntry(groupId: groupId, draft: draft)
            dismiss()
            // The entry is saved by now; a failed icon change is reported, not retried here (a
            // second Done on a new entry would create a duplicate).
            applyIcon(to: id)
        } catch {
            self.error = VaultSession.message(for: error)
        }
    }
}

/// One row of the additional URLs; the core trims, de-duplicates and drops empty ones.
private struct UrlDraft: Identifiable {
    let id = UUID()
    var text: String
}

extension EntryEditorView {
    /// Only an icon the user picked in this editor is sent, so history gets no pointless version.
    /// Without one, the website's favicon may replace the default icon.
    private func applyIcon(to id: String) {
        do {
            switch iconChoice {
            case nil: session.downloadIconIfDefault(entryId: id)
            case .builtin(let index): try session.setEntryIcon(entryId: id, icon: .builtin(index: index))
            case .image(let png): try session.setEntryIconImage(entryId: id, png: png)
            }
        } catch {
            session.report(error)
        }
    }
}

private struct FieldDraft: Identifiable {
    let id = UUID()
    var key: String
    var value: String
    var protected: Bool
}

extension FieldDraft {
    init(_ field: CustomField) {
        self.init(key: field.key, value: field.value, protected: field.protected)
    }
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
