import XCTest
import OxkeyKit
@testable import Oxkey

/// The agent socket against the real OpenSSH tools: `ssh-add -L` lists the keys and
/// `ssh-keygen -Y sign -U` signs through the agent, `-Y check-novalidate` verifies the result.
final class SSHAgentTests: XCTestCase {
    private var keys: URL {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<4 { url.deleteLastPathComponent() }
        return url.appendingPathComponent("core/tests/fixtures/ssh")
    }

    @MainActor
    private func agent() throws -> (sock: String, dir: URL) {
        let db = try tempCopy()
        let vault = try Vault.open(path: db.path, password: "weakbox-test", keyfilePath: nil)
        var ids: [String] = []
        func collect(_ g: GroupNode) { ids += g.entries.map(\.id); g.children.forEach(collect) }
        collect(vault.root())
        for (id, name) in zip(ids, ["ed25519", "rsa"]) {
            let settings = """
            <?xml version="1.0"?><EntrySettings><AllowUseOfSshKey>true</AllowUseOfSshKey>\
            <UseConfirmConstraint>false</UseConfirmConstraint><Location><SelectedType>attachment</SelectedType>\
            <AttachmentName>\(name)</AttachmentName></Location></EntrySettings>
            """
            try vault.addAttachment(entryId: id, name: name, data: Data(contentsOf: keys.appendingPathComponent(name)))
            try vault.addAttachment(entryId: id, name: "KeeAgent.settings", data: Data(settings.utf8))
        }
        // short path: a socket path is limited to 104 bytes
        let sock = "/tmp/oxk-\(UUID().uuidString.prefix(8)).sock"
        let socket = SSHAgentSocket(path: URL(fileURLWithPath: sock)) { message in
            if case .response(let reply) = vault.sshAgentHandle(request: message, approved: false) { return reply }
            return sshAgentFailure()
        }
        try socket.start()
        addTeardownBlock { socket.stop() }
        return (sock, db.deletingLastPathComponent())
    }

    private func run(_ tool: String, _ args: [String], sock: String, input: Data? = nil) throws -> (status: Int32, out: String) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: tool)
        process.arguments = args
        process.environment = ["SSH_AUTH_SOCK": sock]
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = pipe
        let stdin = Pipe()
        process.standardInput = stdin
        try process.run()
        if let input { stdin.fileHandleForWriting.write(input) }
        try? stdin.fileHandleForWriting.close()
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        return (process.terminationStatus, String(decoding: data, as: UTF8.self))
    }

    @MainActor
    func testSshAddListsTheKeys() throws {
        let (sock, _) = try agent()
        let (status, out) = try run("/usr/bin/ssh-add", ["-L"], sock: sock)
        XCTAssertEqual(status, 0, out)
        XCTAssertTrue(out.contains("ssh-ed25519"), out)
        XCTAssertTrue(out.contains("ssh-rsa"), out)
    }

    @MainActor
    func testSshKeygenSignsThroughTheAgent() throws {
        let (sock, dir) = try agent()
        let message = dir.appendingPathComponent("message.txt")
        try Data("payload".utf8).write(to: message)
        for name in ["ed25519", "rsa"] {
            let pub = keys.appendingPathComponent("\(name).pub")
            let sign = try run("/usr/bin/ssh-keygen", ["-Y", "sign", "-U", "-f", pub.path, "-n", "oxkey", message.path], sock: sock)
            XCTAssertEqual(sign.status, 0, "\(name): \(sign.out)")
            let signature = message.appendingPathExtension("sig")
            let check = try run(
                "/usr/bin/ssh-keygen",
                ["-Y", "check-novalidate", "-n", "oxkey", "-s", signature.path],
                sock: sock, input: Data("payload".utf8))
            XCTAssertEqual(check.status, 0, "\(name): \(check.out)")
            try? FileManager.default.removeItem(at: signature)
        }
    }

    @MainActor
    func testUnknownMessageGetsAFailureFrame() throws {
        let (sock, _) = try agent()
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        defer { close(fd) }
        var address = try BrowserSocket.address(URL(fileURLWithPath: sock))
        let connected = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
            }
        }
        XCTAssertEqual(connected, 0)
        let request: [UInt8] = [0, 0, 0, 1, 99]
        XCTAssertEqual(write(fd, request, request.count), request.count)
        var reply = [UInt8](repeating: 0, count: 5)
        XCTAssertEqual(read(fd, &reply, 5), 5)
        XCTAssertEqual(reply, [0, 0, 0, 1, 5])
    }
}
