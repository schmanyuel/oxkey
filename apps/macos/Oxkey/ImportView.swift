import SwiftUI
import UniformTypeIdentifiers
import OxkeyKit

/// File > Import…: pick a 1Password 1PUX, Bitwarden JSON, KeePass XML or CSV export, review the columns, import.
struct ImportFlow: ViewModifier {
    @Bindable var session: VaultSession

    @State private var pending: PendingImport?

    func body(content: Content) -> some View {
        content
            .fileImporter(
                isPresented: $session.importRequested,
                allowedContentTypes: [.commaSeparatedText, .tabSeparatedText, .json, .xml, .plainText]
                    + [UTType(filenameExtension: "1pux")].compactMap { $0 }
            ) { result in
                do {
                    let url = try result.get()
                    pending = PendingImport(table: try VaultSession.readImport(at: url), fileName: url.lastPathComponent)
                } catch {
                    session.report(error)
                }
            }
            .sheet(item: $pending) { ImportView(table: $0.table, fileName: $0.fileName).sheetAppearance() }
    }
}

private struct PendingImport: Identifiable {
    let id = UUID()
    let table: CsvTable
    let fileName: String
}

/// Shows each column of the export with an example value and what it becomes. Nothing is written before
/// Import.
private struct ImportView: View {
    let fileName: String

    @State private var table: CsvTable
    @State private var groupName: String
    @Environment(\.dismiss) private var dismiss
    @Environment(VaultSession.self) private var session

    private static let fields: [(ImportField, String)] = [
        (.ignore, "Ignore"), (.title, "Title"), (.username, "Username"), (.password, "Password"),
        (.url, "URL"), (.notes, "Notes"), (.otp, "One-Time Code"), (.group, "Group"),
        (.tags, "Tags"), (.custom, "Custom Field"), (.protectedCustom, "Protected Field"),
    ]

    init(table: CsvTable, fileName: String) {
        self.fileName = fileName
        _table = State(initialValue: table)
        _groupName = State(initialValue: "Imported from \((fileName as NSString).deletingPathExtension)")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Import \u{201C}\(fileName)\u{201D}").font(.title2.weight(.semibold))
            Text("\(table.rows.count) \(table.rows.count == 1 ? "row" : "rows"). Check what each column becomes. Nothing is written until you click Import.")
                .foregroundStyle(.secondary)
            ScrollView {
                Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 8) {
                    GridRow {
                        Text("Column")
                        Text("Example")
                        Text("Becomes")
                    }
                    .font(.subheadline.weight(.semibold))
                    Divider()
                    ForEach(table.headers.indices, id: \.self) { i in
                        GridRow {
                            Text(table.headers[i].isEmpty ? "Column \(i + 1)" : table.headers[i]).lineLimit(1)
                            Text(example(column: i))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                                .frame(maxWidth: 220, alignment: .leading)
                            Picker("Becomes", selection: $table.mapping[i]) {
                                ForEach(Self.fields, id: \.0) { Text($0.1).tag($0.0) }
                            }
                            .labelsHidden()
                            .frame(width: 160)
                        }
                    }
                }
                .padding(.vertical, 4)
            }
            .frame(minHeight: 160, maxHeight: 340)
            ForEach(table.warnings, id: \.self) { warning in
                Label(warning, systemImage: "info.circle.fill").foregroundStyle(.secondary)
            }
            LabeledContent("Into new group") {
                TextField("Group", text: $groupName).labelsHidden()
            }
            Label("The exported file holds your passwords in plain text. Delete it once the import worked.", systemImage: "exclamationmark.triangle.fill")
                .foregroundStyle(.orange)
                .font(.callout)
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Import") {
                    do {
                        try session.importCSV(table, groupName: groupName)
                        dismiss()
                    } catch {
                        session.report(error)
                    }
                }
                .keyboardShortcut(.defaultAction)
                .disabled(groupName.trimmingCharacters(in: .whitespaces).isEmpty || table.mapping.allSatisfy { $0 == .ignore })
            }
        }
        .padding(20)
        .frame(width: 620)
    }

    /// The first value of the column; hidden for passwords, one-time codes and protected fields.
    private func example(column: Int) -> String {
        guard let value = table.rows.lazy.map({ $0[column] }).first(where: { !$0.isEmpty }) else { return "—" }
        return [.password, .otp, .protectedCustom].contains(table.mapping[column]) ? "••••••••" : value.replacingOccurrences(of: "\n", with: " ")
    }
}
