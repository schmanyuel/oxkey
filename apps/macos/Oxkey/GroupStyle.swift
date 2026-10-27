import AppKit
import SwiftUI
import OxkeyKit

/// Sidebar look of a group: an SF Symbol guessed from its name (English and German keywords)
/// and a stable colour hashed from the name.
enum GroupStyle {
    private static let rules: [(symbol: String, keywords: [String])] = [
        ("briefcase", ["work", "arbeit", "job", "office", "büro"]),
        ("person", ["personal", "privat", "private", "persönlich"]),
        ("building.columns", ["bank", "finance", "finanzen", "money", "geld"]),
        ("cart", ["shop", "einkauf"]),
        ("envelope", ["email", "mail"]),
        ("bubble.left.and.bubble.right", ["social", "chat", "messenger"]),
        ("chevron.left.forwardslash.chevron.right", ["dev", "code", "github", "programming"]),
        ("server.rack", ["server", "hosting", "cloud"]),
        ("gamecontroller", ["game", "gaming", "spiele"]),
        ("airplane", ["travel", "reisen", "urlaub"]),
        ("house", ["home", "zuhause", "haus", "family", "familie"]),
        ("wifi", ["wifi", "wlan", "network", "netzwerk", "router"]),
        ("square.and.arrow.down", ["import"]),
    ]

    /// Light value first (darker, about 3:1 on the light sidebar), dark value second.
    private static func pair(_ light: UInt32, _ dark: UInt32) -> Color {
        func ns(_ hex: UInt32) -> NSColor {
            NSColor(srgbRed: CGFloat(hex >> 16 & 0xFF) / 255, green: CGFloat(hex >> 8 & 0xFF) / 255,
                    blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
        }
        return Color(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? ns(dark) : ns(light)
        })
    }

    static let palette: [Color] = [
        pair(0x2F76B8, 0x6AA8E0),  // blue
        pair(0x6F55C4, 0xA18CE6),  // purple
        pair(0x2E8F58, 0x6CC492),  // green
        pair(0x228F8F, 0x5EC4C4),  // teal
        pair(0xA87A00, 0xE5B53A),  // yellow
        pair(0xBE4A86, 0xE07BB0),  // pink
        pair(0xC04A38, 0xE07A6A),  // red
        pair(0xB86A1F, 0xE39A55),  // orange
    ]

    static func symbol(forName name: String) -> String {
        let words = name.lowercased().split { !$0.isLetter && !$0.isNumber }
        return rules.first { rule in
            words.contains { word in rule.keywords.contains { word.hasPrefix($0) } }
        }?.symbol ?? "folder"
    }

    static func colorIndex(forName name: String) -> Int {
        // FNV-1a 32-bit: stable across launches, unlike `hashValue`.
        var hash: UInt32 = 2_166_136_261
        for byte in name.lowercased().utf8 { hash = (hash ^ UInt32(byte)) &* 16_777_619 }
        return Int(hash % UInt32(palette.count))
    }

    static func color(forName name: String) -> Color { palette[colorIndex(forName: name)] }

    /// The built-in folder icons (closed/open): groups left at KeePass's default.
    static func isFolder(_ icon: EntryIcon) -> Bool {
        if case .builtin(let index) = icon { return index == 48 || index == 49 }
        return false
    }
}
