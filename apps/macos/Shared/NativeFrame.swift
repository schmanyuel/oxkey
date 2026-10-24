import Foundation

/// Native messaging framing, used between browser and host and between host and app: a 4-byte
/// little-endian length, then that many bytes of UTF-8 JSON. Larger frames than `maxLength` are
/// refused in both directions, and the side that sees one closes the connection.
enum NativeFrame {
    static let maxLength = 1 << 20

    enum Failure: Error {
        case tooLarge(Int)
    }

    static func encode(_ payload: Data) throws -> Data {
        guard payload.count <= maxLength else { throw Failure.tooLarge(payload.count) }
        return withUnsafeBytes(of: UInt32(payload.count).littleEndian) { Data($0) } + payload
    }

    /// Removes one complete frame from the front of `buffer` and returns its payload; nil (and
    /// `buffer` untouched) while the frame is incomplete. Throws as soon as a header announces an
    /// oversize frame, without waiting for its payload.
    static func next(from buffer: inout Data) throws -> Data? {
        guard buffer.count >= 4 else { return nil }
        let length = buffer.prefix(4).reversed().reduce(0) { $0 << 8 | Int($1) }
        guard length <= maxLength else { throw Failure.tooLarge(length) }
        guard buffer.count >= 4 + length else { return nil }
        let payload = Data(buffer.dropFirst(4).prefix(length))
        buffer.removeFirst(4 + length)
        return payload
    }
}

/// Writes all of `data` to `fd`; false once a write fails (closed peer, timeout).
func writeAll(_ fd: Int32, _ data: Data) -> Bool {
    data.withUnsafeBytes { raw in
        guard let base = raw.baseAddress else { return true }
        var offset = 0
        while offset < raw.count {
            let n = write(fd, base + offset, raw.count - offset)
            if n < 0 {
                if errno == EINTR { continue }
                return false
            }
            offset += n
        }
        return true
    }
}

enum BridgePaths {
    /// ~/Library/Application Support/Oxkey/Browser/bridge.sock; the app creates the directory
    /// with mode 0700. Must stay below 104 bytes (sun_path).
    static var socket: URL {
        URL.applicationSupportDirectory
            .appendingPathComponent("Oxkey/Browser", isDirectory: true)
            .appendingPathComponent("bridge.sock")
    }

    /// Name of the native messaging host in the browsers' manifests.
    static let hostName = "dev.oxkey.browser"
}
