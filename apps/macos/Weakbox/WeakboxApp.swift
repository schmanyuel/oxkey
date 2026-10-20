import SwiftUI

@main
struct WeakboxApp: App {
    @State private var session = VaultSession()

    var body: some Scene {
        WindowGroup {
            Group {
                if session.state == .unlocked {
                    BrowserView()
                } else {
                    UnlockView()
                }
            }
            .environment(session)
        }
        .defaultSize(width: 960, height: 600)
        .windowResizability(.contentMinSize)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("Open…") { session.requestOpen() }
                    .keyboardShortcut("o")
                    .disabled(session.state == .unlocking)
                Button("Lock") { session.lock() }
                    .keyboardShortcut("l")
                    .disabled(session.state != .unlocked)
            }
        }
    }
}
