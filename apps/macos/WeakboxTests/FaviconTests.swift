import XCTest
@testable import Weakbox

final class FaviconTests: XCTestCase {
    private let base = URL(string: "https://example.org/app/")!

    private func links(_ html: String) -> [String] {
        Favicon.iconLinks(html: html, base: base).map(\.absoluteString)
    }

    func testIconAndShortcutIcon() {
        let html = #"<head><link rel="icon" href="/a.png"><link rel="shortcut icon" href="b.ico"></head>"#
        XCTAssertEqual(links(html), ["https://example.org/a.png", "https://example.org/app/b.ico"])
    }

    func testLargestSizeThenAppleTouchIconFirst() {
        let html = """
        <link rel="icon" href="/small.png" sizes="32x32">
        <link rel="icon" href="/plain.png">
        <link rel="apple-touch-icon" href="/apple.png" sizes="180x180">
        <link rel="apple-touch-icon" href="/apple-nosize.png">
        """
        XCTAssertEqual(links(html), [
            "https://example.org/apple.png", "https://example.org/small.png",
            "https://example.org/apple-nosize.png", "https://example.org/plain.png",
        ])
    }

    func testSingleQuotesAndReversedAttributeOrder() {
        XCTAssertEqual(links("<link href='/q.png' rel='icon'>"), ["https://example.org/q.png"])
    }

    func testProtocolRelativeHref() {
        XCTAssertEqual(links(#"<link rel="icon" href="//cdn.example.net/i.png">"#), ["https://cdn.example.net/i.png"])
    }

    func testIgnoresStylesheetsAndMissingHref() {
        let html = #"<link rel="stylesheet" href="/s.css"><link rel="icon"><link rel="preload" href="/x.png">"#
        XCTAssertEqual(links(html), [])
    }

    /// Cancelled before it starts, `fetch` must throw before any request goes out.
    func testFetchRethrowsCancellation() async {
        let task = Task { try await Favicon.fetch(for: URL(string: "https://example.org")!) }
        task.cancel()
        do {
            _ = try await task.value
            XCTFail("expected CancellationError")
        } catch {
            XCTAssertTrue(error is CancellationError)
        }
    }
}
