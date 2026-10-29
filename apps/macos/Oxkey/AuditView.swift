import OxkeyKit
import SwiftUI

/// "Audit Passwords…": weak and reused passwords, and, when asked, ones found in known breaches.
struct AuditView: View {
    @Environment(VaultSession.self) private var session
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            content
            Divider()
            HStack {
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
            }
            .padding(12)
        }
        .frame(width: 520, height: 560)
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Audit Passwords").font(.title2.weight(.semibold))
            HStack {
                Button {
                    Task { await session.runBreachCheck() }
                } label: {
                    Text(session.breachCounts == nil ? "Check for Breached Passwords" : "Check Again")
                }
                .disabled(session.isCheckingBreaches || session.isAuditing)
                if session.isCheckingBreaches { ProgressView().controlSize(.small) }
            }
            Text("Sends only the first 5 characters of each password's SHA-1 hash to haveibeenpwned.com, never the password. Off until you press the button.")
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            if let error = session.breachCheckError {
                Label(error, systemImage: "exclamationmark.triangle.fill")
                    .font(.callout)
                    .foregroundStyle(.red)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
    }

    @ViewBuilder private var content: some View {
        if session.isAuditing || session.auditReport == nil {
            ProgressView("Checking passwords…").frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if let report = session.auditReport {
            let counts = session.breachCounts ?? [:]
            let breached = session.allEntries.filter { counts[$0.id] != nil }
            if report.weak.isEmpty && report.reused.isEmpty && breached.isEmpty {
                ContentUnavailableView(
                    "No Problems Found",
                    systemImage: "checkmark.shield",
                    description: Text(session.breachCounts == nil
                        ? "No weak or reused passwords. The breach check has not run."
                        : "No weak, reused or breached passwords.")
                )
            } else {
                List {
                    if !breached.isEmpty {
                        Section("Found in Breaches") {
                            ForEach(breached, id: \.id) { entry in
                                row(entry, detail: "\(counts[entry.id] ?? 0) times")
                            }
                        }
                    }
                    if !report.weak.isEmpty {
                        Section("Weak") {
                            ForEach(report.weak, id: \.id) { row($0) }
                        }
                    }
                    ForEach(Array(report.reused.enumerated()), id: \.offset) { _, group in
                        Section("Reused by \(group.entries.count) entries") {
                            ForEach(group.entries, id: \.id) { row($0) }
                        }
                    }
                }
                .scrollContentBackground(.hidden)
            }
        }
    }

    private func row(_ entry: EntrySummary, detail: String? = nil) -> some View {
        Button {
            session.show(entryId: entry.id)
            dismiss()
        } label: {
            HStack(spacing: 10) {
                EntryIconView(icon: entry.icon, size: 22, title: entry.title)
                VStack(alignment: .leading, spacing: 1) {
                    Text(entry.title)
                    if !entry.username.isEmpty {
                        Text(entry.username).font(.caption).foregroundStyle(.secondary)
                    }
                }
                Spacer()
                if let detail { Text(detail).font(.caption).foregroundStyle(.red) }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
