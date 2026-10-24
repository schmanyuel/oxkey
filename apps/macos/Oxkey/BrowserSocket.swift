import Darwin
import Foundation
import os

/// The app's end of the native messaging host's socket (`BridgePaths.socket`), off the main actor.
/// The first frame of a connection goes to `onRelay`; every later one to `onRequest`, strictly one
/// after the other (the next is not handed on before the previous one is answered), and the
/// answer goes back as a frame. A connection is closed when `onRelay` refuses it, it sends an
/// oversize frame, a write fails or its peer runs as another user.
///
/// No peer can hold up the others: sockets are non-blocking, and output waits in a buffer per peer
/// until the peer reads it. A peer is closed when more than `maxQueuedFrames` requests wait for
/// their turn, more than `maxPendingOutput` bytes wait for it to read, or buffered output has not
/// drained within `drainDeadline` seconds.
final class BrowserSocket: @unchecked Sendable {
    typealias ConnectionID = Int

    static let maxQueuedFrames = 32
    static let maxPendingOutput = 2 << 20
    static let drainDeadline: TimeInterval = 10

    private final class Peer {
        let fd: Int32
        let reader: DispatchSourceRead
        let writer: DispatchSourceWrite
        let frames: AsyncStream<Data>.Continuation
        var input = Data()
        /// Output not written yet: `output[written...]`.
        var output = Data()
        var written = 0
        /// The writer source is resumed (output is waiting for the peer).
        var writing = false
        /// Bumped whenever the output drained; a drain deadline only fires for its own round.
        var drained = 0

        init(fd: Int32, reader: DispatchSourceRead, writer: DispatchSourceWrite,
             frames: AsyncStream<Data>.Continuation) {
            (self.fd, self.reader, self.writer, self.frames) = (fd, reader, writer, frames)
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
    /// The open connections, readable from `serve` without waiting for `queue`.
    private let open = OSAllocatedUnfairLock(initialState: Set<ConnectionID>())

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

    /// Queues one frame, in call order; payloads over `NativeFrame.maxLength` and empty ones are left out.
    func send(_ payload: Data, to id: ConnectionID) {
        guard !payload.isEmpty, let frame = try? NativeFrame.encode(payload) else { return }
        queue.async {
            guard let peer = self.peers[id] else { return }
            peer.output.append(frame)
            guard peer.output.count - peer.written <= Self.maxPendingOutput else { return self.drop(id) }
            self.flush(id)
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
        // a vanished peer must not kill the app, and a slow one must not block the queue
        guard getpeereid(fd, &uid, &gid) == 0, uid == getuid(),
              setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size)) == 0,
              fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK) == 0
        else {
            close(fd)
            return
        }
        lastID += 1
        let id = lastID
        // the request being handled is out of the buffer: this many more may wait behind it
        let (frames, continuation) = AsyncStream.makeStream(
            of: Data.self, bufferingPolicy: .bufferingOldest(Self.maxQueuedFrames))
        let reader = DispatchSource.makeReadSource(fileDescriptor: fd, queue: queue)
        let writer = DispatchSource.makeWriteSource(fileDescriptor: fd, queue: queue)
        let peer = Peer(fd: fd, reader: reader, writer: writer, frames: continuation)
        reader.setEventHandler { self.receive(id) }
        writer.setEventHandler { self.flush(id) }
        // both sources watch the fd: cancel the writer once the reader is gone, close after both
        reader.setCancelHandler {
            peer.writer.cancel()
            if !peer.writing { peer.writer.resume() } // a suspended source never finishes cancelling
        }
        writer.setCancelHandler { close(fd) }
        peers[id] = peer
        open.withLock { _ = $0.insert(id) }
        reader.resume() // the writer stays suspended until output waits
        Task { await self.serve(id, frames) }
    }

    private func receive(_ id: ConnectionID) {
        guard let peer = peers[id] else { return }
        var chunk = [UInt8](repeating: 0, count: 64 * 1024)
        let n = read(peer.fd, &chunk, chunk.count)
        if n < 0, errno == EINTR || errno == EAGAIN { return }
        guard n > 0 else { return drop(id) }
        peer.input.append(contentsOf: chunk[..<n])
        do {
            while let frame = try NativeFrame.next(from: &peer.input) {
                // too many requests waiting: close instead of dropping one silently
                if case .dropped = peer.frames.yield(frame) { return drop(id) }
            }
        } catch {
            drop(id)
        }
    }

    /// Writes what the peer takes without blocking; the rest waits for the writer source.
    private func flush(_ id: ConnectionID) {
        guard let peer = peers[id] else { return }
        while peer.written < peer.output.count {
            let n = peer.output.withUnsafeBytes {
                write(peer.fd, $0.baseAddress! + peer.written, $0.count - peer.written)
            }
            if n > 0 {
                peer.written += n
            } else if n < 0, errno == EINTR {
                continue
            } else if n < 0, errno == EAGAIN {
                break
            } else {
                return drop(id)
            }
        }
        if peer.written == peer.output.count {
            peer.output = Data()
            peer.written = 0
            peer.drained += 1
            if peer.writing {
                peer.writer.suspend()
                peer.writing = false
            }
        } else if !peer.writing {
            peer.writer.resume()
            peer.writing = true
            let round = peer.drained
            queue.asyncAfter(deadline: .now() + Self.drainDeadline) {
                // ids are never reused: the same id is the same peer
                guard self.peers[id]?.drained == round else { return }
                self.drop(id)
            }
        }
    }

    private func drop(_ id: ConnectionID) {
        guard let peer = peers.removeValue(forKey: id) else { return }
        open.withLock { _ = $0.remove(id) }
        peer.frames.finish()
        peer.reader.cancel() // its cancel handler cancels the writer, whose handler closes the fd
    }

    // MARK: Requests (off `queue`)

    private func serve(_ id: ConnectionID, _ frames: AsyncStream<Data>) async {
        var relayed = false
        for await frame in frames {
            // frames still buffered after a close are not handled
            guard open.withLock({ $0.contains(id) }) else { break }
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
