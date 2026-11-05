import AppKit
import SwiftUI

extension View {
    /// The main window forces a dark colorScheme, but a sheet is its own window and follows the
    /// system look. Give the sheet content that same look, or light mode mixes dark controls with
    /// a white background (or white text on white).
    func sheetAppearance() -> some View {
        environment(\.colorScheme, NSApp.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? .dark : .light)
    }
}
