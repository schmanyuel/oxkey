import AppKit
import SwiftUI
import UniformTypeIdentifiers
import OxkeyKit

/// An entry or group icon: a KeePass built-in icon drawn as an SF Symbol, or the custom PNG
/// stored in the database. An entry with the default key icon and a `title` gets a letter tile
/// instead, the same graphite tile with an orange letter as in the browser extension.
struct EntryIconView: View {
    let icon: EntryIcon
    var size: CGFloat = 16
    var title: String?

    @Environment(VaultSession.self) private var session

    var body: some View {
        Group {
            if case .builtin(0) = icon, let letter = title?.first(where: \.isLetter) {
                LetterTile(letter: letter, size: size)
            } else {
                symbolOrImage
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    @ViewBuilder
    private var symbolOrImage: some View {
        switch icon {
        case .builtin(let index):
            Image(systemName: Self.symbol(for: index))
                .font(.system(size: size * 0.85))
        case .custom(let id):
            if let image = session.iconImage(id: id) {
                Image(nsImage: image).resizable().interpolation(.high).scaledToFit()
            } else {
                Image(systemName: Self.symbols[0]).font(.system(size: size * 0.85))
            }
        }
    }

    static func symbol(for index: UInt32) -> String {
        symbols.indices.contains(Int(index)) ? symbols[Int(index)] : symbols[0]
    }

    /// The 69 KeePass built-in icons in index order, as the closest SF Symbols on macOS 14.
    static let symbols: [String] = [
        "key", "globe", "exclamationmark.triangle", "server.rack", "bookmark",                  // 0-4
        "person.2", "puzzlepiece", "square.and.pencil", "network", "person.crop.rectangle",     // 5-9
        "doc.text", "camera", "antenna.radiowaves.left.and.right", "key.fill", "bolt",          // 10-14
        "doc.viewfinder", "star.circle", "opticaldisc", "display", "envelope",                  // 15-19
        "gearshape", "doc.on.clipboard", "doc.badge.plus", "tv", "bolt.fill",                   // 20-24
        "tray", "internaldrive", "externaldrive", "questionmark.circle", "lock.rectangle",      // 25-29
        "terminal", "printer", "square.grid.2x2", "play", "slider.horizontal.3",                // 30-34
        "desktopcomputer", "archivebox", "creditcard", "internaldrive.fill", "clock",           // 35-39
        "envelope.open", "flag", "memorychip", "trash", "note.text",                            // 40-44
        "hourglass", "info.circle", "shippingbox", "folder", "folder.fill",                     // 45-49
        "folder.badge.plus", "lock.open", "lock.square", "checkmark.circle", "pencil",          // 50-54
        "photo", "book", "list.bullet", "person.crop.circle.badge.checkmark", "wrench",         // 55-59
        "house", "star", "pawprint", "leaf", "apple.logo",                                      // 60-64
        "text.book.closed", "dollarsign.circle", "checkmark.seal", "iphone",                    // 65-68
    ]
}

private struct LetterTile: View {
    let letter: Character
    let size: CGFloat

    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        RoundedRectangle(cornerRadius: size / 4, style: .continuous)
            .fill(colorScheme == .dark ? Color(red: 0.227, green: 0.227, blue: 0.259) : Color(red: 0.165, green: 0.165, blue: 0.188))
            .overlay {
                Text(String(letter).uppercased())
                    .font(.system(size: size * 0.5, weight: .semibold, design: .rounded))
                    .foregroundStyle(Color(red: 1, green: 0.604, blue: 0.302))
            }
    }
}

/// What the user picked in the entry editor, applied on Save.
enum IconChoice {
    case builtin(UInt32)
    case image(png: Data)
}

/// Grid of the built-in icons plus "Choose Image…" and "Download Favicon".
struct IconPickerView: View {
    let current: EntryIcon
    /// The URL field's text; the favicon is fetched from this site.
    let url: String
    /// False hides "Choose Image…" and "Download Favicon" (group icons are built-in only).
    var allowsImages = true
    let choose: (IconChoice) -> Void

    @State private var error: String?
    @State private var downloading = false
    @State private var download: Task<Void, Never>?

    private let columns = Array(repeating: GridItem(.fixed(34), spacing: 4), count: 8)

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            LazyVGrid(columns: columns, spacing: 4) {
                ForEach(0..<UInt32(EntryIconView.symbols.count), id: \.self) { index in
                    cell(index)
                }
            }
            if allowsImages {
                HStack {
                    Button("Choose Image…", action: chooseImage)
                    Button("Download Favicon", action: downloadFavicon)
                        .disabled(siteURL == nil || downloading)
                        .help("Contacts the website to fetch its icon")
                    if downloading { ProgressView().controlSize(.small) }
                    if let error { Text(error).font(.callout).foregroundStyle(.red) }
                }
            }
        }
        .padding(14)
        .onDisappear { download?.cancel() }
    }

    private func cell(_ index: UInt32) -> some View {
        Button { choose(.builtin(index)) } label: {
            EntryIconView(icon: .builtin(index: index), size: 22)
                .frame(width: 32, height: 32)
                .background(current == .builtin(index: index) ? Color.accentColor.opacity(0.25) : .clear,
                            in: RoundedRectangle(cornerRadius: 6))
        }
        .buttonStyle(.borderless)
    }

    private var siteURL: URL? { Favicon.siteURL(url) }

    private func downloadFavicon() {
        guard let siteURL else { return }
        error = nil
        downloading = true
        download = Task {
            defer { downloading = false }
            do {
                choose(.image(png: try await Favicon.fetch(for: siteURL)))
            } catch is CancellationError {
                // The popover was closed; nothing to report.
            } catch let failure as Favicon.NotFound {
                error = failure.localizedDescription
            } catch {
                self.error = "Could not reach \(siteURL.host() ?? "the website")."
            }
        }
    }

    private func chooseImage() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        if let image = NSImage(contentsOf: url), let png = IconImage.png128(from: image) {
            error = nil
            choose(.image(png: png))
        } else {
            error = "Not a readable image."
        }
    }
}

enum IconImage {
    /// A 128×128 PNG of the image: scaled to fit with its aspect ratio kept, centered on a
    /// transparent background.
    static func png128(from image: NSImage) -> Data? {
        let side = 128
        let size = image.size
        guard size.width > 0, size.height > 0,
              let rep = NSBitmapImageRep(
                bitmapDataPlanes: nil, pixelsWide: side, pixelsHigh: side, bitsPerSample: 8,
                samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
                bytesPerRow: 0, bitsPerPixel: 0),
              let context = NSGraphicsContext(bitmapImageRep: rep)
        else { return nil }
        let scale = min(CGFloat(side) / size.width, CGFloat(side) / size.height)
        let w = size.width * scale, h = size.height * scale
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = context
        context.imageInterpolation = .high
        image.draw(in: NSRect(x: (CGFloat(side) - w) / 2, y: (CGFloat(side) - h) / 2, width: w, height: h),
                   from: .zero, operation: .sourceOver, fraction: 1)
        NSGraphicsContext.restoreGraphicsState()
        return rep.representation(using: .png, properties: [:])
    }
}
