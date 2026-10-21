import AppKit

/// Copies secrets to the pasteboard and clears them again after a delay,
/// but only if nothing else has been copied in the meantime.
@MainActor
final class Clipboard {
    private let pasteboard: NSPasteboard
    private var lastCopyChangeCount: Int?

    init(pasteboard: NSPasteboard = .general) {
        self.pasteboard = pasteboard
    }

    func copy(_ s: String, clearAfter: Duration = .seconds(30)) {
        // currentHostOnly keeps the secret out of Universal Clipboard (other devices).
        pasteboard.prepareForNewContents(with: .currentHostOnly)
        pasteboard.setString(s, forType: .string)
        // Hint for clipboard managers to skip this item (nspasteboard.org convention).
        pasteboard.setData(Data(), forType: NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType"))
        let expected = pasteboard.changeCount
        lastCopyChangeCount = expected
        Task {
            try? await Task.sleep(for: clearAfter)
            clearIfUnchanged(expectedChangeCount: expected)
        }
    }

    func clearIfUnchanged(expectedChangeCount: Int) {
        guard pasteboard.changeCount == expectedChangeCount else { return }
        pasteboard.clearContents()
    }
}

extension Clipboard {
    /// Clears the last copied secret right now (on lock), unless the user copied something else since.
    func clearLastCopy() {
        guard let count = lastCopyChangeCount else { return }
        lastCopyChangeCount = nil
        clearIfUnchanged(expectedChangeCount: count)
    }
}
