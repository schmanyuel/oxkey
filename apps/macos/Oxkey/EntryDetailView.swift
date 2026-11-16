import AppKit
import QuickLook
import SwiftUI
import UniformTypeIdentifiers
import OxkeyKit

struct EntryDetailView: View {
    let entry: EntryDetail

    @Environment(VaultSession.self) private var session

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 12) {
                        EntryIconView(icon: entry.icon, size: 40, title: entry.title)
                        Text(entry.title).font(.largeTitle.weight(.semibold))
                    }
                    TagChips(tags: entry.tags)
                }

                VStack(spacing: 0) {
                    FieldRow(label: "Username", value: entry.username)
                    FieldRow(label: "Password", value: entry.password, isSecret: true)
                    TotpRow(fields: entry.customFields)
                    FieldRow(label: "URL", value: entry.url)
                    ForEach(entry.extraUrls, id: \.self) { FieldRow(label: "URL", value: $0) }
                    // TOTP settings show as the one-time code, not as raw fields
                    ForEach(entry.customFields.filter { !isTotpField(key: $0.key) && !isExtraUrlKey(key: $0.key) }, id: \.key) { field in
                        FieldRow(label: field.key, value: field.value, isSecret: field.protected)
                    }
                }
                .background(HorizonBackground.card, in: RoundedRectangle(cornerRadius: 10))

                if let passkey = entry.passkey {
                    PasskeySection(passkey: passkey)
                }

                if !entry.notes.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("Notes").font(.subheadline).foregroundStyle(.secondary)
                        Text(entry.notes).textSelection(.enabled)
                    }
                }

                AttachmentsSection(entryId: entry.id, attachments: entry.attachments)

                HistorySection(entryId: entry.id, versions: session.history(entryId: entry.id))
            }
            // keeps the copy buttons near their values in a wide window
            .frame(maxWidth: 640, alignment: .leading)
            .padding(24)
            .frame(maxWidth: .infinity)
        }
    }
}

/// The entry's passkey (KeePassXC's `KPEX_PASSKEY_*` fields), read-only. The private key is shown
/// or copied only after Touch ID.
private struct PasskeySection: View {
    let passkey: Passkey

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Passkey").font(.subheadline).foregroundStyle(.secondary)
            VStack(spacing: 0) {
                FieldRow(label: "Website", value: passkey.relyingParty)
                FieldRow(label: "Username", value: passkey.username)
                FieldRow(label: "Credential ID", value: passkey.credentialId, monospaced: true)
                FieldRow(label: "User Handle", value: passkey.userHandle, monospaced: true)
                if let publicKey = passkey.publicKey {
                    FieldRow(label: "Public Key", value: publicKey, monospaced: true)
                } else {
                    Text("Public key unknown: only P-256 (ES256) keys are read.")
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                }
                FieldRow(
                    label: "Private Key", value: passkey.privateKey, isSecret: true,
                    confirmReason: "show the private key of the passkey for \u{201C}\(passkey.relyingParty)\u{201D}"
                )
            }
            .background(HorizonBackground.card, in: RoundedRectangle(cornerRadius: 10))
        }
    }
}

/// Tags as capsules; clicking one searches for it. Hidden when the entry has none.
private struct TagChips: View {
    let tags: [String]

    @Environment(VaultSession.self) private var session

    var body: some View {
        if !tags.isEmpty {
            HStack {
                ForEach(tags, id: \.self) { tag in
                    Button { session.searchText = tag } label: {
                        Text(tag)
                            .font(.callout)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 3)
                            .background(HorizonBackground.card, in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .help("Search for \(tag)")
                }
            }
        }
    }
}

/// The entry's files: Quick Look, Save As…, Remove, and adding by button or drag and drop. Changes
/// apply right away, like the other edits outside the editor sheet.
private struct AttachmentsSection: View {
    let entryId: String
    let attachments: [AttachmentInfo]

    @State private var importing = false
    @State private var dropTargeted = false
    @State private var toRemove: AttachmentInfo?
    @Environment(VaultSession.self) private var session

    var body: some View {
        @Bindable var session = session
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("Attachments").font(.subheadline).foregroundStyle(.secondary)
                Spacer()
                Button { session.addingSSHKey = AddSSHKeyRequest(entryId: entryId) } label: {
                    Label("Add SSH Key…", systemImage: "key.horizontal")
                }
                .buttonStyle(.borderless)
                .help("Store an SSH private key on this entry so ssh can use it through Oxkey")
                Button { importing = true } label: { Label("Add…", systemImage: "plus") }
                    .buttonStyle(.borderless)
                    .help("Attach files (or drop them here)")
            }
            VStack(spacing: 0) {
                if attachments.isEmpty {
                    Text("Drop files here to attach them.")
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                }
                ForEach(attachments, id: \.name, content: row)
            }
            .background(HorizonBackground.card, in: RoundedRectangle(cornerRadius: 10))
            .overlay {
                if dropTargeted {
                    RoundedRectangle(cornerRadius: 10).stroke(Color.accentColor, lineWidth: 2)
                }
            }
            .dropDestination(for: URL.self) { urls, _ in
                // only files; a dropped web link would otherwise be downloaded
                let files = urls.filter(\.isFileURL)
                attempt { try session.addAttachments(entryId: entryId, files: files) }
                return !files.isEmpty
            } isTargeted: { dropTargeted = $0 }
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
            attempt { try session.addAttachments(entryId: entryId, files: try result.get()) }
        }
        .quickLookPreview($session.previewURL)
        .confirmationDialog(
            "Remove \u{201C}\(toRemove?.name ?? "")\u{201D}?",
            isPresented: Binding(get: { toRemove != nil }, set: { if !$0 { toRemove = nil } }),
            presenting: toRemove
        ) { attachment in
            Button("Remove", role: .destructive) {
                attempt { try session.removeAttachment(entryId: entryId, name: attachment.name) }
            }
        } message: { _ in
            Text("The previous version of the entry, with the file, stays in its history.")
        }
    }

    private func row(_ attachment: AttachmentInfo) -> some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Image(nsImage: NSWorkspace.shared.icon(for: UTType(filenameExtension: (attachment.name as NSString).pathExtension) ?? .data))
                    .resizable()
                    .frame(width: 20, height: 20)
                Text(attachment.name).lineLimit(1).truncationMode(.middle)
                Text(ByteCountFormatter.string(fromByteCount: Int64(attachment.size), countStyle: .file))
                    .foregroundStyle(.secondary)
                Spacer()
                Button { preview(attachment) } label: { Image(systemName: "eye") }
                    .help("Quick Look")
                Button { export(attachment) } label: { Image(systemName: "square.and.arrow.down") }
                    .help("Save As…")
                Button { toRemove = attachment } label: { Image(systemName: "trash") }
                    .help("Remove")
            }
            .buttonStyle(.borderless)
            .padding(.horizontal, 14)
            .padding(.vertical, 8)
            .contentShape(Rectangle())
            .onTapGesture(count: 2) { preview(attachment) }
            Divider().padding(.leading, 14)
        }
    }

    private func preview(_ attachment: AttachmentInfo) {
        attempt { try session.preview(entryId: entryId, name: attachment.name) }
    }

    private func export(_ attachment: AttachmentInfo) {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = VaultSession.fileName(for: attachment.name)
        guard panel.runModal() == .OK, let url = panel.url else { return }
        attempt { try session.attachmentData(entryId: entryId, name: attachment.name).write(to: url, options: .atomic) }
    }

    private func attempt(_ body: () throws -> Void) {
        do { try body() } catch { session.report(error) }
    }
}

/// Older versions of the entry, newest first. Hidden when there are none.
private struct HistorySection: View {
    let entryId: String
    let versions: [HistoryVersion]

    @State private var shown: HistoryVersion?

    var body: some View {
        if !versions.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                Text("History").font(.subheadline).foregroundStyle(.secondary)
                VStack(spacing: 0) {
                    ForEach(versions.reversed(), id: \.index) { version in
                        Button { shown = version } label: {
                            HStack(spacing: 8) {
                                Text(modifiedText(version)).monospacedDigit()
                                Text(version.entry.title).foregroundStyle(.secondary).lineLimit(1)
                                Spacer()
                                Image(systemName: "chevron.right").foregroundStyle(.tertiary)
                            }
                            .padding(.horizontal, 14)
                            .padding(.vertical, 8)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        Divider().padding(.leading, 14)
                    }
                }
                .background(HorizonBackground.card, in: RoundedRectangle(cornerRadius: 10))
            }
            .sheet(isPresented: Binding(get: { shown != nil }, set: { if !$0 { shown = nil } })) {
                if let shown {
                    HistoryVersionView(entryId: entryId, version: shown).sheetAppearance()
                }
            }
        }
    }
}

private func modifiedText(_ version: HistoryVersion) -> String {
    guard let seconds = version.modified else { return "Unknown date" }
    return Date(timeIntervalSince1970: TimeInterval(seconds)).formatted(date: .abbreviated, time: .shortened)
}

/// One older version, read-only, with Restore.
private struct HistoryVersionView: View {
    let entryId: String
    let version: HistoryVersion

    @State private var confirmRestore = false
    @Environment(\.dismiss) private var dismiss
    @Environment(VaultSession.self) private var session

    var body: some View {
        let entry = version.entry
        VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(entry.title).font(.title2.weight(.semibold))
                        Text("Version from \(modifiedText(version))").foregroundStyle(.secondary)
                    }
                    VStack(spacing: 0) {
                        FieldRow(label: "Username", value: entry.username)
                        FieldRow(label: "Password", value: entry.password, isSecret: true)
                        FieldRow(label: "URL", value: entry.url)
                        ForEach(entry.extraUrls, id: \.self) { FieldRow(label: "URL", value: $0) }
                        // TOTP settings show as the one-time code, not as raw fields
                        ForEach(entry.customFields.filter { !isTotpField(key: $0.key) && !isExtraUrlKey(key: $0.key) }, id: \.key) { field in
                            FieldRow(label: field.key, value: field.value, isSecret: field.protected)
                        }
                    }
                    .background(HorizonBackground.card, in: RoundedRectangle(cornerRadius: 10))
                    if !entry.notes.isEmpty {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("Notes").font(.subheadline).foregroundStyle(.secondary)
                            Text(entry.notes).textSelection(.enabled)
                        }
                    }
                    if !entry.attachments.isEmpty {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("Attachments").font(.subheadline).foregroundStyle(.secondary)
                            Text(entry.attachments.map(\.name).joined(separator: ", "))
                        }
                    }
                }
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            Divider()
            HStack {
                Spacer()
                Button("Close") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Restore This Version…") { confirmRestore = true }
            }
            .padding(14)
        }
        .frame(minWidth: 460, minHeight: 420)
        .confirmationDialog("Restore this version?", isPresented: $confirmRestore) {
            Button("Restore") {
                do {
                    try session.restoreVersion(entryId: entryId, index: version.index)
                    dismiss()
                } catch {
                    session.report(error)
                }
            }
        } message: {
            Text("The current version goes into the history, so you can switch back.")
        }
    }
}

/// The current one-time code, updated every second. Hidden for entries without TOTP settings.
private struct TotpRow: View {
    let fields: [CustomField]

    @State private var copied = false
    @Environment(VaultSession.self) private var session

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let result = Result { try totp(fields: fields, unixTime: UInt64(context.date.timeIntervalSince1970)) }
            switch result {
            case .success(nil):
                EmptyView()
            case .success(let code?):
                row {
                    Text(grouped(code.code))
                        .font(.title2.monospacedDigit().weight(.medium))
                        .textSelection(.enabled)
                    Spacer()
                    let tint: Color = code.remaining <= 5 ? .red : .accentColor
                    HStack(spacing: 6) {
                        Text("\(code.remaining) s")
                            .font(.callout.monospacedDigit())
                            .foregroundStyle(code.remaining <= 5 ? Color.red : .secondary)
                        ZStack {
                            Circle().stroke(tint.opacity(0.25), lineWidth: 2.5)
                            Circle()
                                .trim(from: 0, to: Double(code.remaining) / Double(code.period))
                                .stroke(tint, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                                .rotationEffect(.degrees(-90))
                        }
                        .frame(width: 16, height: 16)
                    }
                    .help("Seconds until the next code")
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel("\(code.remaining) seconds until the next code")
                    Button {
                        session.clipboard.copy(code.code)
                        copied = true
                        Task { try? await Task.sleep(for: .seconds(1.5)); copied = false }
                    } label: {
                        Image(systemName: copied ? "checkmark" : "doc.on.doc")
                    }
                    .help("Copy One-Time Code")
                }
            case .failure(let error):
                row {
                    Label(VaultSession.message(for: error), systemImage: "exclamationmark.triangle.fill")
                        .foregroundStyle(.red)
                    Spacer()
                }
            }
        }
    }

    private func row(@ViewBuilder _ content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 3) {
                Text("One-Time Code").font(.subheadline).foregroundStyle(.secondary)
                HStack(spacing: 8, content: content)
            }
            .buttonStyle(.borderless)
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            Divider().padding(.leading, 14)
        }
    }

    /// "123456" -> "123 456", like authenticator apps.
    private func grouped(_ code: String) -> String {
        guard code.count == 6 || code.count == 8 else { return code }
        let mid = code.index(code.startIndex, offsetBy: code.count / 2)
        return "\(code[..<mid]) \(code[mid...])"
    }
}

private struct FieldRow: View {
    let label: String
    let value: String
    var isSecret = false
    var monospaced = false
    /// Set: revealing and copying ask for Touch ID first, with this reason.
    var confirmReason: String?

    @State private var revealed = false
    @State private var copied = false
    @Environment(VaultSession.self) private var session

    var body: some View {
        if !value.isEmpty || isSecret {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: 8) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(label).font(.subheadline).foregroundStyle(.secondary)
                        Text(isSecret && !revealed ? "••••••••••" : value)
                            .font(monospaced || (isSecret && revealed) ? .body.monospaced() : .body)
                            .textSelection(.enabled)
                    }
                    Spacer()
                    if isSecret {
                        Button {
                            if revealed { revealed = false } else { confirmed { revealed = true } }
                        } label: {
                            Image(systemName: revealed ? "eye.slash" : "eye")
                        }
                        .help(revealed ? "Hide" : "Reveal")
                    }
                    Button {
                        confirmed {
                            session.clipboard.copy(value)
                            copied = true
                            Task { try? await Task.sleep(for: .seconds(1.5)); copied = false }
                        }
                    } label: {
                        Image(systemName: copied ? "checkmark" : "doc.on.doc")
                    }
                    .help("Copy \(label)")
                }
                .buttonStyle(.borderless)
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                Divider().padding(.leading, 14)
            }
        }
    }

    /// Runs `action`, after Touch ID if the row asks for it.
    private func confirmed(_ action: @escaping () -> Void) {
        guard let confirmReason else { return action() }
        Task { if await TouchIDStore.confirmOwner(reason: confirmReason) { action() } }
    }
}
