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
                    TotpRow(fields: entry.customFields)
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
                        .font(.title3.monospacedDigit().weight(.medium))
                        .textSelection(.enabled)
                    Spacer()
                    Gauge(value: Double(code.remaining), in: 0...Double(code.period)) {
                        EmptyView()
                    } currentValueLabel: {
                        Text("\(code.remaining)").font(.caption.monospacedDigit())
                    }
                    .gaugeStyle(.accessoryCircularCapacity)
                    .tint(code.remaining <= 5 ? .red : .accentColor)
                    .scaleEffect(0.6)
                    .frame(width: 30, height: 30)
                    .help("Seconds until the next code")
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
