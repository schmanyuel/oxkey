import AppKit
import Observation
import OxkeyKit

/// The browsers' native messaging host manifests (`dev.oxkey.browser.json`), which let the
/// extension start `oxkey-native-host`.
enum BrowserIntegration {
    // replaced in Task 8 by the ID that the extension's manifest key gives
    static let chromiumExtensionID = "hkjkkehihiaoemcmdhfmifdblcogfjna"
    static let firefoxExtensionID = "browser@oxkey.dev"

    /// Data folders under ~/Library/Application Support; the last one is Firefox's.
    static let browserFolders = [
        "BraveSoftware/Brave-Browser", "net.imput.helium", "Chromium", "Google/Chrome", "Vivaldi",
        "Arc/User Data", "Microsoft Edge", "Mozilla",
    ]

    private struct Manifest: Encodable {
        let name = BridgePaths.hostName
        let description = "Oxkey"
        let path: String
        let type = "stdio"
        var allowedOrigins: [String]?
        var allowedExtensions: [String]?
    }

    /// Writes dev.oxkey.browser.json into NativeMessagingHosts of every known browser whose data folder exists.
    @discardableResult
    static func install(hostPath: URL, home: URL = FileManager.default.homeDirectoryForCurrentUser) throws -> [URL] {
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        encoder.outputFormatting = [.prettyPrinted, .withoutEscapingSlashes]
        var written: [URL] = []
        for folder in browserFolders {
            let data = support(home).appendingPathComponent(folder, isDirectory: true)
            var isDirectory: ObjCBool = false
            guard FileManager.default.fileExists(atPath: data.path, isDirectory: &isDirectory), isDirectory.boolValue
            else { continue }
            var manifest = Manifest(path: hostPath.path)
            if folder == "Mozilla" {
                manifest.allowedExtensions = [firefoxExtensionID]
            } else {
                manifest.allowedOrigins = ["chrome-extension://\(chromiumExtensionID)/"]
            }
            let file = manifestURL(data)
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try encoder.encode(manifest).write(to: file, options: .atomic)
            written.append(file)
        }
        return written
    }

    /// Removes only our manifests; the NativeMessagingHosts folders and other hosts' files stay.
    static func uninstall(home: URL = FileManager.default.homeDirectoryForCurrentUser) {
        for folder in browserFolders {
            try? FileManager.default.removeItem(at: manifestURL(support(home).appendingPathComponent(folder)))
        }
    }

    private static func support(_ home: URL) -> URL {
        home.appendingPathComponent("Library/Application Support", isDirectory: true)
    }

    private static func manifestURL(_ data: URL) -> URL {
        data.appendingPathComponent("NativeMessagingHosts/\(BridgePaths.hostName).json")
    }
}

/// Runs the browser integration while `Preferences.browserIntegration` is on: the manifests, the
/// socket, and one bridge connection per socket connection.
@MainActor
@Observable
final class BrowserService {
    /// Opens a window by id; set by a view that has `openWindow`.
    @ObservationIgnored var openWindow: ((String) -> Void)?
    /// For the settings; refreshed by `refreshPaired()`.
    private(set) var paired: [PairedBrowser] = []

    @ObservationIgnored private let session: VaultSession
    @ObservationIgnored private let pairing = BrowserPairing()
    @ObservationIgnored private var bridge: BrowserBridge!
    /// One for the app's lifetime, so connection ids never repeat across restarts.
    @ObservationIgnored private var socket: BrowserSocket!
    @ObservationIgnored private var running = false
    @ObservationIgnored private var connections: [BrowserSocket.ConnectionID: BrowserBridge.Connection] = [:]
    @ObservationIgnored private var defaultsObserver: NSObjectProtocol?

    init(session: VaultSession) {
        self.session = session
        bridge = BrowserBridge(
            session: session, pairing: pairing,
            confirmPairing: { browser, code in Self.confirmPairing(browser: browser, code: code) },
            openMainWindow: { [weak self] in self?.openWindow?("main") },
            openGenerator: { [weak self] in
                NSApp.activate()
                self?.openWindow?("generator")
            },
            choosePasskey: { rpId, options in Self.choosePasskey(rpId: rpId, from: options) })
        socket = BrowserSocket(
            path: BridgePaths.socket,
            onRelay: { [weak self] id, frame in await self?.relay(id, frame) ?? false },
            onRequest: { [weak self] id, frame in await self?.request(id, frame) ?? Data() },
            onClose: { [weak self] id in Task { @MainActor in self?.connections[id] = nil } })
        update()
        defaultsObserver = NotificationCenter.default.addObserver(
            forName: UserDefaults.didChangeNotification, object: session.defaults, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.update() }
        }
    }

    func refreshPaired() {
        paired = pairing.list()
    }

    func removePairing(id: String) {
        bridge.removePairing(id: id)
        refreshPaired()
    }

    /// Starts or stops to match the setting. The manifests are rewritten on every start, so a moved
    /// app heals at the next launch. Never under XCTest: the test host would take over the real socket.
    private func update() {
        let wanted = session.defaults.bool(forKey: Preferences.browserIntegration)
            && ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil
        if wanted, !running {
            start()
        } else if !wanted, running {
            socket.stop()
            running = false
            connections = [:]
            BrowserIntegration.uninstall()
        }
    }

    private func start() {
        let host = Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/oxkey-native-host")
        do {
            try BrowserIntegration.install(hostPath: host)
        } catch {
            NSLog("Oxkey: writing the browser manifests failed: \(error)")
        }
        do {
            try socket.start()
            running = true
        } catch {
            NSLog("Oxkey: starting the browser socket failed: \(error)")
        }
    }

    private func relay(_ id: BrowserSocket.ConnectionID, _ frame: Data) -> Bool {
        guard running, let connection = bridge.connection(relay: frame) else { return false }
        connection.send = { [socket] in socket?.send($0, to: id) }
        connections[id] = connection
        return true
    }

    private func request(_ id: BrowserSocket.ConnectionID, _ frame: Data) async -> Data {
        guard let connection = connections[id] else { return Data() }
        return await bridge.handle(frame, on: connection)
    }

    /// Asks which of several passkeys of a site signs in; the entry's id, or nil if cancelled.
    private static func choosePasskey(rpId: String, from options: [PasskeyMatch]) -> String? {
        NSApp.activate()
        let alert = NSAlert()
        alert.messageText = "Sign in to \(rpId) with a passkey"
        alert.informativeText = "Choose the account."
        let menu = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 280, height: 26))
        for option in options {
            menu.addItem(withTitle: option.username.isEmpty ? option.title : "\(option.title) — \(option.username)")
        }
        alert.accessoryView = menu
        alert.addButton(withTitle: "Continue")
        alert.addButton(withTitle: "Cancel")
        guard alert.runModal() == .alertFirstButtonReturn else { return nil }
        return options[menu.indexOfSelectedItem].entryId
    }

    private static func confirmPairing(browser: String, code: String) -> Bool {
        NSApp.activate()
        let alert = NSAlert()
        alert.messageText = "Pair \(browser)?"
        alert.informativeText = "Continue only if \(browser) shows the code \(code)."
        alert.addButton(withTitle: "Pair")
        alert.addButton(withTitle: "Don't Pair")
        return alert.runModal() == .alertFirstButtonReturn
    }
}
