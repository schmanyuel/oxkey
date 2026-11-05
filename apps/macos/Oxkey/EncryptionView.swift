import AppKit
import SwiftUI
import OxkeyKit

/// Sheet: cipher, memory and unlock time of the open database. Written right away.
/// The unlock time is a target; Oxkey times this Mac and picks the Argon2 iterations for it.
struct EncryptionView: View {
    @Environment(VaultSession.self) private var session
    @Environment(\.dismiss) private var dismiss

    private static let unlockTimes = [500, 1000, 1500, 3000]  // ms
    private static let memories = [64, 128, 256, 512]  // MiB

    @State private var current: EncryptionSettings?
    @State private var cipher: Cipher = .aes256
    @State private var memoryMib = 64
    @State private var unlockMs = 1000
    @State private var iterations: UInt64?  // nil while measuring
    @State private var error: String?
    @State private var isWorking = false

    private var parallelism: UInt32 { current.map { $0.parallelism > 0 ? $0.parallelism : 4 } ?? 4 }
    private var locked: Bool { session.needsFormatUpgrade }
    private var canApply: Bool { iterations != nil && !isWorking && !locked }

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            VStack(alignment: .leading, spacing: 4) {
                Text("Encryption").font(.headline)
                Text("How \u{201C}\(session.fileURL?.lastPathComponent ?? "this database")\u{201D} is protected. A longer unlock time and more memory make guessing your password slower for someone who has the file. Saves right away.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }

            if let current {
                LabeledContent("Now") {
                    Text(Self.summary(current)).foregroundStyle(.secondary)
                }
                .font(.callout)
            }

            if locked {
                Label("This database is still KDBX 3.1, which has no Argon2. Save it once to upgrade it to KDBX 4, then come back.", systemImage: "info.circle")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }

            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 12, verticalSpacing: 12) {
                GridRow {
                    Text("Unlock time").gridColumnAlignment(.trailing)
                    Picker("Unlock time", selection: $unlockMs) {
                        ForEach(Self.unlockTimes, id: \.self) { Text(Self.label(ms: $0)).tag($0) }
                    }
                    .labelsHidden()
                    .pickerStyle(.segmented)
                }
                GridRow {
                    Text("Memory")
                    Picker("Memory", selection: $memoryMib) {
                        ForEach(Self.memories, id: \.self) { Text("\($0) MiB").tag($0) }
                    }
                    .labelsHidden()
                    .pickerStyle(.segmented)
                }
                GridRow {
                    Text("Cipher")
                    Picker("Cipher", selection: $cipher) {
                        Text("AES-256").tag(Cipher.aes256)
                        Text("ChaCha20").tag(Cipher.chaCha20)
                    }
                    .labelsHidden()
                    .pickerStyle(.segmented)
                }
            }
            .disabled(locked || isWorking)

            VStack(alignment: .leading, spacing: 4) {
                if let iterations {
                    Text("Argon2id \u{00B7} \(memoryMib) MiB \u{00B7} \(parallelism) lanes \u{00B7} \(iterations) iterations")
                        .monospacedDigit()
                } else {
                    HStack(spacing: 6) {
                        ProgressView().controlSize(.small)
                        Text("Timing this Mac\u{2026}")
                    }
                }
                Text("Memory is what holds back graphics-card attacks; iterations only add time. Iterations are measured on this Mac, so a slower Mac unlocks this database more slowly than the time shown.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .font(.callout)

            if let error {
                Label(error, systemImage: "exclamationmark.triangle.fill")
                    .foregroundStyle(.red).font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
            }

            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                    .disabled(isWorking)
                Button("Apply") { Task { await apply() } }
                    .keyboardShortcut(.defaultAction)
                    .disabled(!canApply)
            }
        }
        .padding(20)
        .frame(width: 480)
        // The main window forces a dark colorScheme, but a sheet is its own window and follows the
        // system look. Give the content that same look, or light mode shows white text on white.
        .environment(\.colorScheme, NSApp.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? .dark : .light)
        .interactiveDismissDisabled(isWorking)
        .onAppear(perform: load)
        .task(id: Measure(memoryMib: memoryMib, unlockMs: unlockMs)) { await measure() }
    }

    private struct Measure: Equatable {
        let memoryMib: Int
        let unlockMs: Int
    }

    private func load() {
        guard current == nil, let settings = session.encryptionSettings() else { return }
        current = settings
        cipher = settings.cipher == .twofish ? .aes256 : settings.cipher
        if Self.memories.contains(Int(settings.memoryMib)) { memoryMib = Int(settings.memoryMib) }
    }

    private func measure() async {
        iterations = nil
        let memory = UInt32(memoryMib), lanes = parallelism, target = UInt32(unlockMs)
        let result = await Task.detached { measureIterations(memoryMib: memory, parallelism: lanes, targetMs: target) }.value
        if !Task.isCancelled { iterations = result }
    }

    private func apply() async {
        guard let iterations else { return }
        isWorking = true
        error = nil
        let settings = EncryptionSettings(
            cipher: cipher, kdf: .argon2id, iterations: iterations,
            memoryMib: UInt32(memoryMib), parallelism: parallelism)
        if let message = await session.changeEncryption(settings) {
            error = message
            isWorking = false
        } else {
            dismiss()
        }
    }

    static func label(ms: Int) -> String {
        ms % 1000 == 0 ? "\(ms / 1000) s" : String(format: "%.1f s", Double(ms) / 1000)
    }

    static func summary(_ s: EncryptionSettings) -> String {
        let cipher: String
        switch s.cipher {
        case .aes256: cipher = "AES-256"
        case .chaCha20: cipher = "ChaCha20"
        case .twofish: cipher = "Twofish"
        }
        switch s.kdf {
        case .aes: return "\(cipher) \u{00B7} AES-KDF \u{00B7} \(s.iterations) rounds"
        case .argon2d, .argon2id:
            let kdf = s.kdf == .argon2id ? "Argon2id" : "Argon2d"
            return "\(cipher) \u{00B7} \(kdf) \u{00B7} \(s.memoryMib) MiB \u{00B7} \(s.parallelism) lanes \u{00B7} \(s.iterations) iterations"
        }
    }
}
