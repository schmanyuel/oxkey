import AppKit
import XCTest
@testable import Weakbox

@MainActor
final class ClipboardTests: XCTestCase {
    private func makePasteboard() -> NSPasteboard {
        NSPasteboard(name: .init(UUID().uuidString))
    }

    func testClearsWhenUnchanged() {
        let pb = makePasteboard()
        let clipboard = Clipboard(pasteboard: pb)
        clipboard.copy("secret", clearAfter: .seconds(3600))
        XCTAssertEqual(pb.string(forType: .string), "secret")
        clipboard.clearIfUnchanged(expectedChangeCount: pb.changeCount)
        XCTAssertNil(pb.string(forType: .string))
    }

    func testKeepsWhenChangedByUser() {
        let pb = makePasteboard()
        let clipboard = Clipboard(pasteboard: pb)
        clipboard.copy("secret", clearAfter: .seconds(3600))
        let expected = pb.changeCount
        pb.clearContents()
        pb.setString("user copied", forType: .string)
        clipboard.clearIfUnchanged(expectedChangeCount: expected)
        XCTAssertEqual(pb.string(forType: .string), "user copied")
    }

    func testAutoClearsAfterDelay() async throws {
        let pb = makePasteboard()
        let clipboard = Clipboard(pasteboard: pb)
        clipboard.copy("secret", clearAfter: .milliseconds(100))
        try await Task.sleep(for: .milliseconds(500))
        XCTAssertNil(pb.string(forType: .string))
    }
}
