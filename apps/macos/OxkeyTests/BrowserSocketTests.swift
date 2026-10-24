import Darwin
import XCTest
@testable import Oxkey

final class BrowserSocketTests: XCTestCase {
    private var dir: URL!
    private var path: URL!
    private var socket: BrowserSocket!
    private let closed = Closed()

    /// IDs passed to `onClose`, written off the main thread.
    final class Closed: @unchecked Sendable {
        private let lock = NSLock()
        private var ids: [Int] = []
        func add(_ id: Int) { lock.withLock { ids.append(id) } }
        var count: Int { lock.withLock { ids.count } }
    }

    override func setUpWithError() throws {
        // short: sun_path holds 104 bytes, and the per-user temp folder is long
        dir = URL(fileURLWithPath: "/tmp/oxkey-\(UUID().uuidString.prefix(8))")
        path = dir.appendingPathComponent("Browser/bridge.sock")
        socket = makeSocket { _, frame in frame } // echo
    }

    private func makeSocket(onRequest: @escaping @Sendable (Int, Data) async -> Data) -> BrowserSocket {
        let closed = closed
        return BrowserSocket(
            path: path,
            onRelay: { _, frame in
                (try? JSONSerialization.jsonObject(with: frame) as? [String: Any])?["relay"] != nil
            },
            onRequest: onRequest,
            onClose: { closed.add($0) })
    }

    override func tearDownWithError() throws {
        socket.stop()
        try? FileManager.default.removeItem(at: dir)
    }

    // MARK: Client

    private func connect() throws -> Int32 {
        let fd = Darwin.socket(AF_UNIX, SOCK_STREAM, 0)
        XCTAssertGreaterThanOrEqual(fd, 0)
        addTeardownBlock { close(fd) }
        var on: Int32 = 1
        var timeout = timeval(tv_sec: 5, tv_usec: 0)
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size))
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &timeout, socklen_t(MemoryLayout<timeval>.size))
        var address = try BrowserSocket.address(path)
        let result = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        XCTAssertEqual(result, 0, "connect: \(errno)")
        return fd
    }

    private func write(_ fd: Int32, _ json: String) throws {
        XCTAssertTrue(writeAll(fd, try NativeFrame.encode(Data(json.utf8))))
    }

    /// Bytes read past the last returned frame, per client fd.
    private var received: [Int32: Data] = [:]

    /// The next frame, or nil once the app closed the connection.
    private func read(_ fd: Int32) throws -> Data? {
        var chunk = [UInt8](repeating: 0, count: 4096)
        while true {
            if let frame = try NativeFrame.next(from: &received[fd, default: Data()]) { return frame }
            let n = Darwin.read(fd, &chunk, chunk.count)
            XCTAssertGreaterThanOrEqual(n, 0, "read timed out")
            guard n > 0 else { return nil }
            received[fd, default: Data()].append(contentsOf: chunk[..<n])
        }
    }

    private func mode(_ url: URL) throws -> Int {
        try XCTUnwrap(FileManager.default.attributesOfItem(atPath: url.path)[.posixPermissions] as? Int)
    }

    // MARK: Tests

    func testRelayThenRequestsInOrder() throws {
        // a stale socket file from a crash does not stop the start
        try FileManager.default.createDirectory(at: path.deletingLastPathComponent(), withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o755])
        try Data().write(to: path)
        try socket.start()
        XCTAssertEqual(try mode(path.deletingLastPathComponent()), 0o700)
        XCTAssertEqual(try mode(path), 0o600)

        let fd = try connect()
        try write(fd, #"{"relay":{"caller":"chrome-extension://x/","browser":"Brave Browser"}}"#)
        try write(fd, #"{"id":1,"type":"hello"}"#)
        try write(fd, #"{"id":2,"type":"status"}"#)
        XCTAssertEqual(try read(fd), Data(#"{"id":1,"type":"hello"}"#.utf8))
        XCTAssertEqual(try read(fd), Data(#"{"id":2,"type":"status"}"#.utf8))

        socket.send(Data(#"{"event":"status"}"#.utf8), to: 1)
        XCTAssertEqual(try read(fd), Data(#"{"event":"status"}"#.utf8))
    }

    func testFirstFrameMustBeRelay() throws {
        try socket.start()
        let fd = try connect()
        try write(fd, #"{"id":1,"type":"hello"}"#)
        XCTAssertNil(try read(fd))
    }

    func testOversizeHeaderCloses() throws {
        try socket.start()
        let fd = try connect()
        try write(fd, #"{"relay":{"caller":"","browser":""}}"#)
        let header = withUnsafeBytes(of: UInt32(NativeFrame.maxLength + 1).littleEndian) { Data($0) }
        XCTAssertTrue(writeAll(fd, header))
        XCTAssertNil(try read(fd))
    }

    func testStopClosesConnectionsAndRemovesSocket() throws {
        try socket.start()
        let fd = try connect()
        try write(fd, #"{"relay":{"caller":"","browser":""}}"#)
        try write(fd, #"{"id":1}"#)
        XCTAssertNotNil(try read(fd))
        socket.stop()
        XCTAssertFalse(FileManager.default.fileExists(atPath: path.path))
        XCTAssertNil(try read(fd))
        let deadline = Date().addingTimeInterval(5)
        while closed.count == 0, Date() < deadline { Thread.sleep(forTimeInterval: 0.01) }
        XCTAssertEqual(closed.count, 1)
    }

    func testStalledPeerDoesNotBlockOthers() throws {
        try socket.start()
        // sends requests whose echoes fill its socket buffer many times over, and never reads
        let stalled = try connect()
        try write(stalled, #"{"relay":{"caller":"","browser":""}}"#)
        let big = "{\"pad\":\"" + String(repeating: "x", count: 60_000) + "\"}"
        for _ in 0..<20 { try write(stalled, big) }

        let start = Date()
        let fd = try connect()
        try write(fd, #"{"relay":{"caller":"","browser":""}}"#)
        try write(fd, #"{"id":1}"#)
        XCTAssertEqual(try read(fd), Data(#"{"id":1}"#.utf8))
        XCTAssertLessThan(Date().timeIntervalSince(start), 1)

        let stopping = Date()
        socket.stop()
        XCTAssertLessThan(Date().timeIntervalSince(stopping), 1)
    }

    func testTooManyQueuedRequestsClose() throws {
        socket = makeSocket { _, frame in
            try? await Task.sleep(for: .seconds(2))
            return frame
        }
        try socket.start()
        let fd = try connect()
        try write(fd, #"{"relay":{"caller":"","browser":""}}"#)
        // one in the handler, the cap waiting, one more is too many
        for i in 0...(BrowserSocket.maxQueuedFrames + 1) { try write(fd, #"{"id":\#(i)}"#) }
        let start = Date()
        XCTAssertNil(try read(fd))
        XCTAssertLessThan(Date().timeIntervalSince(start), 1.5) // closed before the first answer
    }
}
