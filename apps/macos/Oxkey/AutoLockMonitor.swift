import AppKit
import CoreGraphics

/// Calls `VaultSession.autoLock()` after the inactivity time from the settings, and on sleep,
/// screen lock and screen saver start.
@MainActor
final class AutoLockMonitor {
    private let session: VaultSession
    private var observers: [(NotificationCenter, NSObjectProtocol)] = []
    private var timer: Timer?

    init(session: VaultSession) {
        self.session = session
        let workspace = NSWorkspace.shared.notificationCenter
        for name in [NSWorkspace.willSleepNotification, NSWorkspace.screensDidSleepNotification, NSWorkspace.sessionDidResignActiveNotification] {
            observe(workspace, name)
        }
        // not public API constants, but stable for many macOS versions
        for name in ["com.apple.screenIsLocked", "com.apple.screensaver.didstart"] {
            observe(DistributedNotificationCenter.default(), .init(name))
        }
        // ponytail: polls every 15 s, so a lock comes up to 15 s late; fine for minute settings
        timer = Timer.scheduledTimer(withTimeInterval: 15, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.checkIdle() }
        }
    }

    private func observe(_ center: NotificationCenter, _ name: Notification.Name) {
        let token = center.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.session.defaults.bool(forKey: Preferences.lockOnSleep) else { return }
                self.session.autoLock()
            }
        }
        observers.append((center, token))
    }

    private func checkIdle() {
        let minutes = session.defaults.integer(forKey: Preferences.autoLockMinutes)
        guard minutes > 0 else { return }
        // seconds since the last keyboard, mouse or trackpad input anywhere in this login session
        let anyInput = CGEventType(rawValue: ~0)!
        let idle = CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: anyInput)
        if idle >= Double(minutes * 60) { session.autoLock() }
    }
}
