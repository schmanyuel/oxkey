import AppKit
import Observation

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

    /// Extension IDs typed in the settings: 32 letters a-p (Chrome's ID alphabet), split on anything else.
    /// Browsers that give an unpacked extension an ID of their own (Search) need theirs listed.
    static func extensionIDs(from text: String) -> [String] {
        text.split(whereSeparator: { !$0.isLetter }).map { $0.lowercased() }
            .filter { $0.range(of: "^[a-p]{32}$", options: .regularExpression) != nil && $0 != chromiumExtensionID }
    }

    /// Writes dev.oxkey.browser.json into NativeMessagingHosts of every known browser whose data folder exists.
    /// `extraIDs` are allowed in the Chromium-family manifests next to the extension's own ID.
    @discardableResult
    static func install(hostPath: URL, extraIDs: [String] = [], home: URL = FileManager.default.homeDirectoryForCurrentUser) throws -> [URL] {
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
                manifest.allowedOrigins = ([chromiumExtensionID] + extraIDs).map { "chrome-extension://\($0)/" }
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
    /// The extra extension IDs the manifests were written with.
    @ObservationIgnored private var installedIDs: [String] = []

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
            openEntry: { [weak self] id in
                NSApp.activate()
                self?.openWindow?("main")
                session.show(entryId: id)
            },
            openSearch: { [weak self] query in
                NSApp.activate()
                self?.openWindow?("main")
                session.selectedGroupId = VaultSession.allEntriesId
                session.searchText = query
            })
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
        } else if wanted, extraIDs != installedIDs {
            installManifests()
        } else if !wanted, running {
            socket.stop()
            running = false
            connections = [:]
            BrowserIntegration.uninstall()
        }
    }

    private var extraIDs: [String] {
        BrowserIntegration.extensionIDs(from: session.defaults.string(forKey: Preferences.browserExtensionIDs) ?? "")
    }

    private func installManifests() {
        let host = Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/oxkey-native-host")
        installedIDs = extraIDs
        do {
            try BrowserIntegration.install(hostPath: host, extraIDs: installedIDs)
        } catch {
            NSLog("Oxkey: writing the browser manifests failed: \(error)")
        }
    }

    private func start() {
        installManifests()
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
