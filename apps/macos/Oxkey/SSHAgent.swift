import AppKit
import Darwin
import Foundation
import OxkeyKit
import os

/// The SSH agent's Unix socket: one thread per connection, each message (4-byte big-endian length,
/// then the body) goes to `respond` and its result back the same way. Only the same user may
/// connect; at most `maxConnections` at a time and messages up to `maxMessage` bytes.
final class SSHAgentSocket: @unchecked Sendable {
    static let maxMessage = 256 * 1024
    static let maxConnections = 16

    private struct State {
        var listener: Int32 = -1
        var peers = Set<Int32>()
    }

    private let path: URL
    private let respond: @Sendable (Data) -> Data
    private let state = OSAllocatedUnfairLock(initialState: State())

    init(path: URL, respond: @escaping @Sendable (Data) -> Data) {
        self.path = path
        self.respond = respond
    }

    /// Creates `~/.ssh` (0700) when missing, replaces a stale socket (never any other file at the
    /// path) and listens with mode 0600.
    func start() throws {
        guard state.withLock({ $0.listener }) < 0 else { return }
        let dir = path.deletingLastPathComponent()
        if !FileManager.default.fileExists(atPath: dir.path) {
            try FileManager.default.createDirectory(
                at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        }
        var address = try BrowserSocket.address(path)
        var info = stat()
        if lstat(path.path, &info) == 0 {
            guard info.st_mode & S_IFMT == S_IFSOCK else { throw POSIXError(.EEXIST) }
            unlink(path.path)
        }
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw Self.lastError() }
        let bound = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                bind(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        guard bound == 0, chmod(path.path, 0o600) == 0, listen(fd, 8) == 0 else {
            let error = Self.lastError()
            close(fd)
            unlink(path.path)
            throw error
        }
        state.withLock { $0.listener = fd }
        Thread.detachNewThread { self.acceptLoop(fd) }
    }

    /// Closes every connection and removes the socket file.
    func stop() {
        let listener = state.withLock { s -> Int32 in
            defer { s.listener = -1 }
            // a shut down peer wakes its blocked read; its thread closes the descriptor
            for fd in s.peers { shutdown(fd, SHUT_RDWR) }
            return s.listener
        }
        guard listener >= 0 else { return }
        close(listener)
        unlink(path.path)
    }

    // MARK: Connections

    private func acceptLoop(_ listener: Int32) {
        while state.withLock({ $0.listener }) == listener {
            var ready = pollfd(fd: listener, events: Int16(POLLIN), revents: 0)
            // wakes up now and then to notice `stop()`, which cannot interrupt a blocked accept
            guard poll(&ready, 1, 250) > 0 else { continue }
            let fd = accept(listener, nil, nil)
            guard fd >= 0 else { continue }
            var uid = uid_t()
            var gid = gid_t()
            var on: Int32 = 1
            let admitted = getpeereid(fd, &uid, &gid) == 0 && uid == getuid()
                && setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size)) == 0
                && state.withLock { s in
                    guard s.listener == listener, s.peers.count < Self.maxConnections else { return false }
                    s.peers.insert(fd)
                    return true
                }
            guard admitted else {
                close(fd)
                continue
            }
            Thread.detachNewThread { self.serve(fd) }
        }
    }

    private func serve(_ fd: Int32) {
        defer {
            _ = state.withLock { $0.peers.remove(fd) }
            close(fd)
        }
        while let message = Self.readMessage(fd) {
            let reply = respond(message)
            var frame = withUnsafeBytes(of: UInt32(reply.count).bigEndian) { Data($0) }
            frame.append(reply)
            guard Self.writeAll(fd, frame) else { return }
        }
    }

    /// One message, or nil when the peer closed, sent nothing usable or sent too much.
    private static func readMessage(_ fd: Int32) -> Data? {
        guard let head = readExactly(fd, 4) else { return nil }
        let length = Int(head.reduce(UInt32(0)) { $0 << 8 | UInt32($1) })
        guard length > 0, length <= maxMessage else { return nil }
        return readExactly(fd, length)
    }

    private static func readExactly(_ fd: Int32, _ count: Int) -> Data? {
        var data = Data(count: count)
        var done = 0
        while done < count {
            let n = data.withUnsafeMutableBytes { read(fd, $0.baseAddress! + done, count - done) }
            if n < 0, errno == EINTR { continue }
            guard n > 0 else { return nil }
            done += n
        }
        return data
    }

    private static func writeAll(_ fd: Int32, _ data: Data) -> Bool {
        var done = 0
        while done < data.count {
            let n = data.withUnsafeBytes { write(fd, $0.baseAddress! + done, data.count - done) }
            if n < 0, errno == EINTR { continue }
            guard n > 0 else { return false }
            done += n
        }
        return true
    }

    private static func lastError() -> POSIXError {
        POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
    }
}

/// Runs the SSH agent while `Preferences.sshAgent` is on. The core answers (`Vault.sshAgentHandle`);
/// this only owns the socket and asks Touch ID for keys with a confirm constraint. While the
/// database is locked the agent refuses every request, so `ssh` moves on to its other keys.
@MainActor
@Observable
final class SSHAgentService {
    /// `SSH_AUTH_SOCK` / `IdentityAgent` value for the settings.
    nonisolated static let socketPath = FileManager.default.homeDirectoryForCurrentUser
        .appendingPathComponent(".ssh/oxkey-agent.sock")

    /// Why the socket could not be opened; shown in the settings.
    private(set) var error: String?

    @ObservationIgnored private let session: VaultSession
    @ObservationIgnored private var socket: SSHAgentSocket!
    @ObservationIgnored private var running = false
    /// A Touch ID sheet is showing: the next confirmation is denied instead of stacked.
    @ObservationIgnored private var prompting = false
    @ObservationIgnored private var defaultsObserver: NSObjectProtocol?

    init(session: VaultSession) {
        self.session = session
        socket = SSHAgentSocket(path: Self.socketPath) { [weak self] message in
            self?.answer(message) ?? Self.refusal
        }
        update()
        defaultsObserver = NotificationCenter.default.addObserver(
            forName: UserDefaults.didChangeNotification, object: session.defaults, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.update() }
        }
    }

    /// Starts or stops to match the setting. Never under XCTest: the test host would take the real socket.
    private func update() {
        let wanted = session.defaults.bool(forKey: Preferences.sshAgent)
            && ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil
        if wanted, !running {
            do {
                try socket.start()
                running = true
                error = nil
            } catch {
                NSLog("Oxkey: starting the SSH agent failed: \(error)")
                self.error = error.localizedDescription
            }
        } else if !wanted {
            if running { socket.stop() }
            running = false
            error = nil
        }
    }

    // MARK: Requests (on a connection thread)

    private nonisolated static var refusal: Data { sshAgentFailure() }

    private nonisolated func answer(_ message: Data) -> Data {
        guard let vault = onMain({ $0.session.agentVault }) else { return Self.refusal }
        switch vault.sshAgentHandle(request: message, approved: false) {
        case .response(let reply):
            return reply
        case .confirm(let title, let fingerprint):
            let approved = onMain { await $0.confirm(title: title, fingerprint: fingerprint) }
            guard approved else { return Self.refusal }
            if case .response(let reply) = vault.sshAgentHandle(request: message, approved: true) {
                return reply
            }
            return Self.refusal
        }
    }

    private func confirm(title: String, fingerprint: String) async -> Bool {
        guard !prompting else { return false }
        prompting = true
        defer { prompting = false }
        return await TouchIDStore.confirmOwner(reason: "Use the SSH key \u{201C}\(title)\u{201D} (\(fingerprint))")
    }

    /// Runs `work` on the main actor and waits for it; only called from connection threads.
    private nonisolated func onMain<T: Sendable>(_ work: @escaping @MainActor (SSHAgentService) async -> T) -> T {
        let result = OSAllocatedUnfairLock<T?>(initialState: nil)
        let done = DispatchSemaphore(value: 0)
        Task { @MainActor in
            let value = await work(self)
            result.withLock { $0 = value }
            done.signal()
        }
        done.wait()
        return result.withLock { $0 }!
    }
}
