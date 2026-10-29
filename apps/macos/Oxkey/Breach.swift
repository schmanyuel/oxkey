import Foundation

/// The Have I Been Pwned range request behind "Check for breached passwords". Only the first five
/// characters of a password's SHA-1 leave the app (k-anonymity); the core matches the rest.
/// Together with `Favicon`, the app's only network access, and only when the user asks.
enum Breach {
    struct Failure: LocalizedError {
        var errorDescription: String? { "The breach check could not reach the service. Try again later." }
    }

    /// The service's answer for `prefix`: one `SUFFIX:COUNT` line per hash starting with it.
    static func fetchRange(prefix: String) async throws -> String {
        // trust boundary: never send anything longer than a hash prefix
        guard prefix.count == 5, prefix.allSatisfy(\.isHexDigit),
              let url = URL(string: "https://api.pwnedpasswords.com/range/\(prefix)") else { throw Failure() }
        var request = URLRequest(url: url, timeoutInterval: 15)
        // padded answers hide how many hashes share the prefix
        request.setValue("true", forHTTPHeaderField: "Add-Padding")
        let (data, response) = try await URLSession(configuration: .ephemeral).data(for: request)
        guard (response as? HTTPURLResponse)?.statusCode == 200,
              let text = String(data: data, encoding: .utf8) else { throw Failure() }
        return text
    }
}
