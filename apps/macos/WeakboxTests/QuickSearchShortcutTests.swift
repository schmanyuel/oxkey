import Carbon.HIToolbox
import XCTest
@testable import Weakbox

final class QuickSearchShortcutTests: XCTestCase {
    func testLabels() {
        XCTAssertEqual(Shortcut.standard.label, "\u{21E7}\u{2318}Space")
        XCTAssertEqual(Shortcut(keyCode: UInt32(kVK_ANSI_K), modifiers: UInt32(controlKey | optionKey)).label, "\u{2303}\u{2325}K")
        XCTAssertEqual(Shortcut(keyCode: UInt32(kVK_F5), modifiers: UInt32(cmdKey)).label, "\u{2318}F5")
    }

    func testEveryRecordableKeyHasAName() {
        let names = [
            kVK_Home: "\u{2196}", kVK_End: "\u{2198}", kVK_PageUp: "\u{21DE}", kVK_PageDown: "\u{21DF}",
            kVK_ForwardDelete: "\u{2326}", kVK_F13: "F13", kVK_F20: "F20", kVK_ANSI_KeypadEnter: "\u{2324}",
        ]
        for (code, name) in names {
            XCTAssertEqual(Shortcut.keyName(UInt32(code)), name)
        }
        // character keys follow the keyboard layout, uppercased: one visible character each
        for code in [kVK_ANSI_A, kVK_ANSI_Z, kVK_ANSI_Semicolon, kVK_ANSI_Keypad5, kVK_ISO_Section] {
            let name = Shortcut.keyName(UInt32(code))
            XCTAssertEqual(name?.count, 1, "key \(code)")
            XCTAssertEqual(name, name?.uppercased())
        }
        // keys without a name cannot be recorded, so no label shows a bare key code
        XCTAssertNil(Shortcut.keyName(UInt32(kVK_Function)))
        let media = NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [.command], timestamp: 0, windowNumber: 0,
            context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false,
            keyCode: UInt16(kVK_Function)
        )!
        XCTAssertNil(Shortcut(event: media))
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
