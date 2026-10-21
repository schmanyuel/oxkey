import Carbon.HIToolbox
import XCTest
@testable import Weakbox

final class QuickSearchShortcutTests: XCTestCase {
    func testLabels() {
        XCTAssertEqual(Shortcut.standard.label, "\u{21E7}\u{2318}Space")
        XCTAssertEqual(Shortcut(keyCode: UInt32(kVK_ANSI_K), modifiers: UInt32(controlKey | optionKey)).label, "\u{2303}\u{2325}K")
        XCTAssertEqual(Shortcut(keyCode: UInt32(kVK_F5), modifiers: UInt32(cmdKey)).label, "\u{2318}F5")
    }

    func testStoredShortcutIsReadBack() {
        let name = "weakbox.tests.\(UUID().uuidString)"
        let defaults = UserDefaults(suiteName: name)!
        addTeardownBlock { UserDefaults().removePersistentDomain(forName: name) }
        Preferences.register(in: defaults)
        XCTAssertEqual(Shortcut.stored(in: defaults), .standard)

        let custom = Shortcut(keyCode: UInt32(kVK_ANSI_K), modifiers: UInt32(controlKey | optionKey))
        defaults.set(Int(custom.keyCode), forKey: Preferences.quickSearchKeyCode)
        defaults.set(Int(custom.modifiers), forKey: Preferences.quickSearchModifiers)
        Preferences.register(in: defaults)
        XCTAssertEqual(Shortcut.stored(in: defaults), custom)
    }

    func testEventNeedsCommandControlOrOption() {
        func event(_ flags: NSEvent.ModifierFlags) -> NSEvent {
            NSEvent.keyEvent(
                with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0, windowNumber: 0,
                context: nil, characters: "k", charactersIgnoringModifiers: "k", isARepeat: false,
                keyCode: UInt16(kVK_ANSI_K)
            )!
        }
        XCTAssertNil(Shortcut(event: event([.shift])))
        XCTAssertNil(Shortcut(event: event([])))
        XCTAssertEqual(
            Shortcut(event: event([.command, .shift])),
            Shortcut(keyCode: UInt32(kVK_ANSI_K), modifiers: UInt32(cmdKey | shiftKey))
        )
    }
}
