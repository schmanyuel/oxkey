import SwiftUI

/// Puts Oxkey's agent into `~/.ssh/config`: a marked block at the top (ssh uses the first
/// `IdentityAgent` it reads, so it wins over later ones). Running it again replaces the block
/// instead of adding another; the file is backed up before every change.
enum SSHConfig {
    static let begin = "# >>> Oxkey SSH agent >>>"
    static let end = "# <<< Oxkey SSH agent <<<"
    static let line = "Host *\n  IdentityAgent ~/.ssh/oxkey-agent.sock\n"
    static var block: String { "\(begin)\n\(line)\(end)\n" }
    static var defaultURL: URL {
        FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".ssh/config")
    }

    struct Outcome: Equatable {
        /// The copy of the old file; nil when the file did not exist or nothing had to change.
        var backup: URL?
        var changed: Bool
    }

    /// `text` with the block at the top, or the existing block replaced in place.
    static func merged(_ text: String) -> String {
        if let b = text.range(of: begin), let e = text.range(of: end, range: b.upperBound..<text.endIndex) {
            var upper = e.upperBound
            if text[upper...].hasPrefix("\n") { upper = text.index(after: upper) }
            return text.replacingCharacters(in: b.lowerBound..<upper, with: block)
        }
        return text.isEmpty ? block : block + "\n" + text
    }

    /// Backs up and rewrites the config. A symlinked config (dotfiles) is written through the link, and
    /// permissions are kept. Throws before touching anything if the file is not UTF-8 text.
    @discardableResult
    static func install(at url: URL = defaultURL, now: Date = Date()) throws -> Outcome {
        let fm = FileManager.default
        let file = url.resolvingSymlinksInPath()
        let dir = file.deletingLastPathComponent()
        try fm.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let exists = fm.fileExists(atPath: file.path)
        let old = exists ? try String(contentsOf: file, encoding: .utf8) : ""
        let new = merged(old)
        if exists, new == old { return Outcome(backup: nil, changed: false) }
        var backup: URL?
        if exists {
            let f = DateFormatter()
            f.locale = Locale(identifier: "en_US_POSIX")
            f.dateFormat = "yyyyMMdd-HHmmss"
            let copy = dir.appendingPathComponent("\(file.lastPathComponent).oxkey-backup-\(f.string(from: now))")
            try fm.copyItem(at: file, to: copy)
            backup = copy
        }
        let mode = (try? fm.attributesOfItem(atPath: file.path)[.posixPermissions]) as? Int ?? 0o600
        try Data(new.utf8).write(to: file, options: .atomic)
        try fm.setAttributes([.posixPermissions: mode], ofItemAtPath: file.path)
        return Outcome(backup: backup, changed: true)
    }
}

/// "Add to ~/.ssh/config…": asks first, then backs up and writes.
struct SSHConfigButton: View {
    @State private var asking = false
    @State private var result: (text: String, failed: Bool)?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Button("Add to ~/.ssh/config\u{2026}") { asking = true }
            if let result {
                Text(result.text).font(.caption).textSelection(.enabled)
                    .foregroundStyle(result.failed ? AnyShapeStyle(.red) : AnyShapeStyle(.secondary))
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .alert("Change ~/.ssh/config?", isPresented: $asking) {
            Button("Back Up and Add") { run() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Oxkey copies your current ~/.ssh/config to a backup file next to it, then adds these lines at the top:\n\n\(SSHConfig.line)\nFrom then on ssh asks Oxkey's agent for keys instead of the system agent. The rest of the file stays as it is.")
        }
    }

    private func run() {
        do {
            let outcome = try SSHConfig.install()
            result = (outcome.changed
                ? "Added to ~/.ssh/config." + (outcome.backup.map { " Backup: \($0.lastPathComponent)" } ?? "")
                : "~/.ssh/config already has this.", false)
        } catch {
            result = ("Could not change ~/.ssh/config: \(error.localizedDescription)", true)
        }
    }
}
