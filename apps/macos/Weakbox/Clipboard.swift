import AppKit

/// Copies secrets to the pasteboard and clears them again after a delay,
/// but only if nothing else has been copied in the meantime.
@MainActor
struct Clipboard {
    private let pasteboard: NSPasteboard

    init(pasteboard: NSPasteboard = .general) {
        self.pasteboard = pasteboard
    }

    func copy(_ s: String, clearAfter: Duration = .seconds(30)) {
        pasteboard.clearContents()
        pasteboard.setString(s, forType: .string)
        // Hint for clipboard managers to skip this item (nspasteboard.org convention).
        pasteboard.setData(Data(), forType: NSPasteboard.PasteboardType("org.nspasteboard.ConcealedType"))
        let expected = pasteboard.changeCount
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
