import SwiftUI
import WeakboxKit

struct EntryDetailView: View {
    let entry: EntryDetail

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                Text(entry.title).font(.largeTitle.weight(.semibold))

                VStack(spacing: 0) {
                    FieldRow(label: "Username", value: entry.username)
                    FieldRow(label: "Password", value: entry.password, isSecret: true)
                    FieldRow(label: "URL", value: entry.url)
                    ForEach(entry.customFields, id: \.key) { field in
                        FieldRow(label: field.key, value: field.value, isSecret: field.protected)
                    }
                }
                .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 10))

                if !entry.notes.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("Notes").font(.subheadline).foregroundStyle(.secondary)
                        Text(entry.notes).textSelection(.enabled)
                    }
                }
            }
            .padding(24)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

private struct FieldRow: View {
    let label: String
    let value: String
    var isSecret = false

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
                            .font(isSecret && revealed ? .body.monospaced() : .body)
                            .textSelection(.enabled)
                    }
                    Spacer()
                    if isSecret {
                        Button { revealed.toggle() } label: {
                            Image(systemName: revealed ? "eye.slash" : "eye")
                        }
                        .help(revealed ? "Hide" : "Reveal")
                    }
                    Button {
                        session.clipboard.copy(value)
                        copied = true
                        Task { try? await Task.sleep(for: .seconds(1.5)); copied = false }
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
}
