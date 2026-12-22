import AppKit
import Foundation

/// Downloads a website's icon. Called when the user asks for it in the icon picker, and after an
/// entry with the default icon is saved while `Preferences.downloadIcons` is on.
enum Favicon {
    struct NotFound: LocalizedError {
        let host: String
        var errorDescription: String? { "No icon found for \(host)" }
    }

    private static let maxBytes = 1_000_000
    private static let maxCandidates = 5
    private static let userAgent =
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15"

    /// An entry's URL field as an http(s) URL, if it is one.
    static func siteURL(_ text: String) -> URL? {
        guard let url = URL(string: text.trimmingCharacters(in: .whitespacesAndNewlines)),
              ["http", "https"].contains(url.scheme?.lowercased()), url.host() != nil else { return nil }
        return url
    }

    /// The site's icon as a 128×128 PNG: the best `<link rel="icon">` of its start page, else
    /// `/favicon.ico`. A `data:` icon is
    /// decoded locally. Requests are https only; an http URL is upgraded.
    static func fetch(for url: URL) async throws -> Data {
        try Task.checkCancellation()
        guard let host = url.host(), !host.isEmpty else { throw NotFound(host: url.absoluteString) }
        var origin = URLComponents()
        origin.scheme = "https"
        origin.host = host
        origin.port = url.port == 80 ? nil : url.port
        origin.path = "/"
        guard let page = origin.url else { throw NotFound(host: host) }

        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 10
        config.timeoutIntervalForResource = 10
        config.httpAdditionalHeaders = ["User-Agent": userAgent]
        let session = URLSession(configuration: config)
        defer { session.finishTasksAndInvalidate() }

        var candidates: [URL] = []
        let html = try await loadOrNil(page, with: session)
        if let html {
            candidates = iconLinks(html: String(decoding: html, as: UTF8.self), base: page)
        }
        // the fallback always gets its try, even behind a long list of <link> icons
        candidates = Array(candidates.prefix(maxCandidates - 1)) + [page.appending(path: "favicon.ico")]

        for candidate in candidates {
            try Task.checkCancellation()
            // bundlers inline small icons into the page, so there is nothing to request
            let data = candidate.scheme?.lowercased() == "data"
                ? inlineData(candidate)
                : try await download(candidate, with: session)
            guard let data,
                  let image = NSImage(data: data),
                  let png = IconImage.png128(from: image)
            else { continue }
            return png
        }
        throw NotFound(host: host)
    }

    /// Icon URLs from the `<link>` tags of `html`, best first: the largest `sizes`, then
    /// apple-touch-icon, then the rest in document order. Relative and protocol-relative hrefs
    /// are resolved against `base`.
    static func iconLinks(html: String, base: URL) -> [URL] {
        var found: [(url: URL, size: Int, apple: Bool)] = []
        for tag in matches(#"<link\b[^>]*>"#, in: html).map(\.[0]) {
            var attrs: [String: String] = [:]
            for m in matches(#"([A-Za-z-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')"#, in: tag, groups: true) {
                attrs[m[0].lowercased()] = m[1].isEmpty ? m[2] : m[1]
            }
            let rel = (attrs["rel"] ?? "").lowercased()
            guard rel.contains("icon"), let href = attrs["href"]?.trimmingCharacters(in: .whitespaces),
                  !href.isEmpty, let url = URL(string: href, relativeTo: base)?.absoluteURL
            else { continue }
            let size = (attrs["sizes"] ?? "").split(separator: " ")
                .compactMap { $0.lowercased().split(separator: "x").first.flatMap { Int($0) } }.max() ?? 0
            found.append((url, size, rel.contains("apple-touch-icon")))
        }
        // Stable on ties, so document order is kept.
        return found.enumerated()
            .sorted { a, b in
                if a.element.size != b.element.size { return a.element.size > b.element.size }
                if a.element.apple != b.element.apple { return a.element.apple }
                return a.offset < b.offset
            }
            .map(\.element.url)
    }

    /// The payload of a `data:` URL; nil for every other scheme, so `file:` is never read.
    static func inlineData(_ url: URL) -> Data? {
        url.scheme?.lowercased() == "data" ? try? Data(contentsOf: url) : nil
    }

    private static func download(_ url: URL, with session: URLSession) async throws -> Data? {
        guard let secure = httpsURL(url) else { return nil }
        return try await loadOrNil(secure, with: session)
    }

    private static func httpsURL(_ url: URL) -> URL? {
        guard var c = URLComponents(url: url, resolvingAgainstBaseURL: true) else { return nil }
        if c.scheme == "http" { c.scheme = "https" }
        return c.scheme == "https" ? c.url : nil
    }

    /// `load`, but nil on any network failure; a cancelled task throws instead.
    private static func loadOrNil(_ url: URL, with session: URLSession) async throws -> Data? {
        let data = try? await load(url, with: session)
        try Task.checkCancellation()
        return data
    }

    /// The body of a 2xx response, reading at most `maxBytes`.
    private static func load(_ url: URL, with session: URLSession) async throws -> Data {
        let (bytes, response) = try await session.bytes(from: url)
        guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
            throw URLError(.badServerResponse)
        }
        var data = Data()
        for try await byte in bytes {
            data.append(byte)
            if data.count >= maxBytes { break }
        }
        return data
    }

    private static func matches(_ pattern: String, in text: String, groups: Bool = false) -> [[String]] {
        guard let regex = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive]) else { return [] }
        let ns = text as NSString
        return regex.matches(in: text, range: NSRange(location: 0, length: ns.length)).map { m in
            if !groups { return [ns.substring(with: m.range)] }
            return (1..<m.numberOfRanges).map {
                m.range(at: $0).location == NSNotFound ? "" : ns.substring(with: m.range(at: $0))
            }
        }
    }
}
