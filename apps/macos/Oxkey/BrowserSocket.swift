import Darwin
import Foundation

/// The app's end of the native messaging host's socket (`BridgePaths.socket`), off the main actor.
/// The first frame of a connection goes to `onRelay`; every later one to `onRequest`, strictly one
/// after the other (the next is not handed on before the previous one is answered), and the
/// answer goes back as a frame. A connection is closed when `onRelay` refuses it, it sends an
/// oversize frame, a write fails or its peer runs as another user.
final class BrowserSocket: @unchecked Sendable {
    typealias ConnectionID = Int

    private final class Peer {
        let fd: Int32
        let source: DispatchSourceRead
        let frames: AsyncStream<Data>.Continuation
        var buffer = Data()

        init(fd: Int32, source: DispatchSourceRead, frames: AsyncStream<Data>.Continuation) {
            (self.fd, self.source, self.frames) = (fd, source, frames)
        }
    }

    private let path: URL
    private let onRelay: @Sendable (ConnectionID, Data) async -> Bool
    private let onRequest: @Sendable (ConnectionID, Data) async -> Data
    private let onClose: @Sendable (ConnectionID) -> Void
    /// Every property below, and every socket call, stays on this queue.
    private let queue = DispatchQueue(label: "dev.oxkey.browser-socket")
    private var listener: DispatchSourceRead?
    private var peers: [ConnectionID: Peer] = [:]
    private var lastID = 0

    init(path: URL, onRelay: @escaping @Sendable (ConnectionID, Data) async -> Bool,
         onRequest: @escaping @Sendable (ConnectionID, Data) async -> Data,
         onClose: @escaping @Sendable (ConnectionID) -> Void) {
        self.path = path
        self.onRelay = onRelay
        self.onRequest = onRequest
        self.onClose = onClose
    }

    /// Directory 0700 (also when it already existed), a stale socket file removed, socket 0600.
    func start() throws {
        try queue.sync {
            guard listener == nil else { return }
            let dir = path.deletingLastPathComponent()
            try FileManager.default.createDirectory(
                at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
            guard chmod(dir.path, 0o700) == 0 else { throw Self.lastError() }
            var address = try Self.address(path)
            unlink(path.path)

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
            let source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: queue)
            source.setEventHandler { self.accept(from: fd) }
            source.setCancelHandler { close(fd) }
            source.resume()
            listener = source
        }
    }

    /// Closes every connection and removes the socket file.
    func stop() {
        queue.sync {
            for id in Array(peers.keys) { drop(id) }
            listener?.cancel()
            listener = nil
            unlink(path.path)
        }
    }

    /// Sends one frame; payloads over `NativeFrame.maxLength` and empty ones are left out.
    func send(_ payload: Data, to id: ConnectionID) {
        guard !payload.isEmpty, let frame = try? NativeFrame.encode(payload) else { return }
        queue.async {
            guard let peer = self.peers[id] else { return }
            if !writeAll(peer.fd, frame) { self.drop(id) }
        }
    }

    static func address(_ path: URL) throws -> sockaddr_un {
        var address = sockaddr_un()
        address.sun_family = sa_family_t(AF_UNIX)
        address.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
        let bytes = Array(path.path.utf8)
        guard bytes.count < MemoryLayout.size(ofValue: address.sun_path) else { throw POSIXError(.ENAMETOOLONG) }
        withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: bytes) }
        return address
    }

    // MARK: Connections (on `queue`)

    private func accept(from listener: Int32) {
        let fd = Darwin.accept(listener, nil, nil)
        guard fd >= 0 else { return }
        var uid = uid_t()
        var gid = gid_t()
        var on: Int32 = 1
        // a peer that stops reading must not stall the queue, and a vanished one must not kill the app
        var timeout = timeval(tv_sec: 5, tv_usec: 0)
        guard getpeereid(fd, &uid, &gid) == 0, uid == getuid(),
              setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size)) == 0,
              setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &timeout, socklen_t(MemoryLayout<timeval>.size)) == 0
        else {
            close(fd)
            return
        }
        lastID += 1
        let id = lastID
        // ponytail: unbounded queue of complete frames; the host only relays what the extension sends
        let (frames, continuation) = AsyncStream.makeStream(of: Data.self)
        let source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: queue)
        source.setEventHandler { self.receive(id) }
        source.setCancelHandler { close(fd) }
        peers[id] = Peer(fd: fd, source: source, frames: continuation)
        source.resume()
        Task { await self.serve(id, frames) }
    }

    private func receive(_ id: ConnectionID) {
        guard let peer = peers[id] else { return }
        var chunk = [UInt8](repeating: 0, count: 64 * 1024)
        let n = read(peer.fd, &chunk, chunk.count)
        if n < 0, errno == EINTR || errno == EAGAIN { return }
        guard n > 0 else { return drop(id) }
        peer.buffer.append(contentsOf: chunk[..<n])
        do {
            while let frame = try NativeFrame.next(from: &peer.buffer) { peer.frames.yield(frame) }
        } catch {
            drop(id)
        }
    }

    private func drop(_ id: ConnectionID) {
        guard let peer = peers.removeValue(forKey: id) else { return }
        peer.frames.finish()
        peer.source.cancel() // its cancel handler closes the fd
    }

    // MARK: Requests (off `queue`)

    private func serve(_ id: ConnectionID, _ frames: AsyncStream<Data>) async {
        var relayed = false
        for await frame in frames {
            // frames still buffered after a close are not handled
            guard queue.sync(execute: { peers[id] != nil }) else { break }
            if relayed {
                send(await onRequest(id, frame), to: id)
            } else if await onRelay(id, frame) {
                relayed = true
            } else {
                queue.async { self.drop(id) }
                break
            }
        }
        onClose(id)
    }

    private static func lastError() -> POSIXError {
        POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
    }
}
