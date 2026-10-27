import XCTest
import OxkeyKit
@testable import Oxkey

final class GroupStyleTests: XCTestCase {
    func testKeywordsInEnglishAndGerman() {
        XCTAssertEqual(GroupStyle.symbol(forName: "Work"), "briefcase")
        XCTAssertEqual(GroupStyle.symbol(forName: "Arbeit"), "briefcase")
        XCTAssertEqual(GroupStyle.symbol(forName: "Online Banking"), "building.columns")
        XCTAssertEqual(GroupStyle.symbol(forName: "Imported from Chrome"), "square.and.arrow.down")
        XCTAssertEqual(GroupStyle.symbol(forName: "privat"), "person")
    }

    func testWholeWordPrefixesOnly() {
        // "network" must not match "work"
        XCTAssertEqual(GroupStyle.symbol(forName: "Network"), "wifi")
        XCTAssertEqual(GroupStyle.symbol(forName: "Misc"), "folder")
    }

    /// FNV-1a 32-bit of the lowercased name: the same on every launch (unlike `hashValue`).
    func testColourIsStableAcrossLaunches() {
        XCTAssertEqual(GroupStyle.colorIndex(forName: "Work"), 0)      // fnv1a("work") = 1536741984
        XCTAssertEqual(GroupStyle.colorIndex(forName: "Banking"), 1)   // 3144023777
        XCTAssertEqual(GroupStyle.colorIndex(forName: "personal"), 5)  // 205118861
    }

    func testFolderIcons() {
        XCTAssertTrue(GroupStyle.isFolder(.builtin(index: 48)))
        XCTAssertTrue(GroupStyle.isFolder(.builtin(index: 49)))
        XCTAssertFalse(GroupStyle.isFolder(.builtin(index: 0)))
    }
}
