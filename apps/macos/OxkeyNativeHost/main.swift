import Darwin
import Foundation

// Native messaging host. The browser starts it with stdin/stdout as the extension's port; it
// connects to the app's socket, introduces the caller with a relay frame and then copies frames
// both ways. It reads no JSON beyond that first frame: the app decides everything.

/// The app's bundle identifier (PRODUCT_BUNDLE_IDENTIFIER of the Oxkey target).
let appBundleID = "dev.oxkey.Oxkey"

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

/// Copies whole frames until `input` closes, a write fails or a frame is too large.
func relay(from input: Int32, to output: Int32) {
    var buffer = Data()
    var chunk = [UInt8](repeating: 0, count: 64 * 1024)
    while true {
        let n = chunk.withUnsafeMutableBytes { read(input, $0.baseAddress, $0.count) }
        if n < 0 && errno == EINTR { continue }
        guard n > 0 else { return }
        buffer.append(contentsOf: chunk[..<n])
        do {
            while let frame = try NativeFrame.next(from: &buffer) {
                guard writeAll(output, try NativeFrame.encode(frame)) else { return }
            }
        } catch {
            return
        }
    }
}

/// A connected socket, or the errno of the failed attempt.
func connectToApp() -> Result<Int32, POSIXError> {
    var address = sockaddr_un()
    address.sun_family = sa_family_t(AF_UNIX)
    address.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
    let path = Array(BridgePaths.socket.path.utf8)
    let fits = withUnsafeMutableBytes(of: &address.sun_path) { sunPath in
        guard path.count < sunPath.count else { return false }
        sunPath.copyBytes(from: path)
        return true
    }
    guard fits else { return .failure(POSIXError(.ENAMETOOLONG)) }

    let fd = socket(AF_UNIX, SOCK_STREAM, 0)
    guard fd >= 0 else { return .failure(POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)) }
    let result = withUnsafePointer(to: &address) {
        $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
            connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
        }
    }
    if result == 0 { return .success(fd) }
    let code = POSIXErrorCode(rawValue: errno) ?? .EIO
    close(fd)
    return .failure(POSIXError(code))
}

/// Starts Oxkey in the background once, then retries every 200 ms for 10 s.
func connectLaunchingApp() -> Int32? {
    switch connectToApp() {
    case .success(let fd): return fd
    case .failure(let error) where error.code == .ENOENT || error.code == .ECONNREFUSED: break
    case .failure: return nil
    }
    let open = Process()
    open.executableURL = URL(fileURLWithPath: "/usr/bin/open")
    open.arguments = ["-g", "-b", appBundleID]
    // stdout is the browser's port: nothing but frames may go there.
    open.standardInput = FileHandle.nullDevice
    open.standardOutput = FileHandle.nullDevice
    try? open.run()
    open.waitUntilExit()

    let deadline = Date().addingTimeInterval(10)
    while Date() < deadline {
        Thread.sleep(forTimeInterval: 0.2)
        if case .success(let fd) = connectToApp() { return fd }
    }
    return nil
}

/// Chromium passes the extension origin as argv[1], Firefox the manifest path and then the
/// add-on ID.
func caller(_ arguments: [String]) -> String {
    if arguments.count > 1, arguments[1].hasPrefix("chrome-extension://") { return arguments[1] }
    if arguments.count > 2 { return arguments[2] }
    return arguments.count > 1 ? arguments[1] : ""
}

/// Name of the browser that started the host, for the pairing prompt only: the outermost `.app`
/// around the parent process (so a browser's helper app still names the browser), else the
/// parent's executable name.
func browserName() -> String {
    var buffer = [UInt8](repeating: 0, count: Int(MAXPATHLEN) * 4)
    let length = Int(proc_pidpath(getppid(), &buffer, UInt32(buffer.count)))
    guard length > 0 else { return "" }
    let executable = URL(fileURLWithPath: String(decoding: buffer.prefix(length), as: UTF8.self))
    var app: URL?
    var url = executable.deletingLastPathComponent()
    while url.path != "/" {
        if url.pathExtension == "app" { app = url }
        url = url.deletingLastPathComponent()
    }
    if let app, let bundle = Bundle(url: app) {
        let name = bundle.object(forInfoDictionaryKey: "CFBundleName") as? String
        return name ?? app.deletingPathExtension().lastPathComponent
    }
    return executable.lastPathComponent
}

func run() -> Never {
    // A closed peer then fails the write instead of killing the host.
    signal(SIGPIPE, SIG_IGN)

    guard let socket = connectLaunchingApp() else {
        let error = Data(#"{"ok":false,"error":"app_unavailable"}"#.utf8)
        _ = writeAll(STDOUT_FILENO, try! NativeFrame.encode(error))
        exit(1)
    }

    let hello = ["relay": ["caller": caller(CommandLine.arguments), "browser": browserName()]]
    guard let json = try? JSONSerialization.data(withJSONObject: hello),
          let frame = try? NativeFrame.encode(json),
          writeAll(socket, frame)
    else { exit(1) }

    Thread {
        relay(from: STDIN_FILENO, to: socket)
        exit(0)
    }.start()
    relay(from: socket, to: STDOUT_FILENO)
    exit(0)
}

run()
