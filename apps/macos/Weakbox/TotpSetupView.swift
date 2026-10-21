import AppKit
import SwiftUI
import UniformTypeIdentifiers
import Vision
import WeakboxKit

enum QRCode {
    /// Text of the first QR code in `image`, if there is one.
    static func read(_ image: NSImage) -> String? {
        guard let cgImage = image.cgImage(forProposedRect: nil, context: nil, hints: nil) else { return nil }
        let request = VNDetectBarcodesRequest()
        request.symbologies = [.qr]
        try? VNImageRequestHandler(cgImage: cgImage).perform([request])
        return request.results?.lazy.compactMap(\.payloadStringValue).first
    }
}

/// Popover of the entry editor: TOTP from a secret key, an otpauth:// URI, or a QR code image
/// (pasted, for example a screenshot copied with ⌃⇧⌘4, or chosen as a file).
struct TotpSetupView: View {
    /// Turns the input into the entry's new custom fields; throws for unusable input.
    let apply: (String) throws -> Void

    @State private var input = ""
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Set Up One-Time Code").font(.headline)
            TextField("Secret key or otpauth:// URI", text: $input)
                .textFieldStyle(.roundedBorder)
                .font(.body.monospaced())
                .frame(width: 340)
                .onSubmit(submit)
            HStack {
                Button("Paste QR Code") { readQR(NSImage(pasteboard: .general)) }
                Button("Choose Image\u{2026}", action: chooseImage)
            }
            .controlSize(.small)
            if let error {
                Label(error, systemImage: "exclamationmark.triangle.fill")
                    .foregroundStyle(.red)
                    .font(.callout)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Spacer()
                Button("Set Up", action: submit)
                    .keyboardShortcut(.defaultAction)
                    .disabled(input.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .padding(16)
        .frame(width: 372)
        .dropDestination(for: Data.self) { items, _ in
            readQR(items.first.flatMap(NSImage.init(data:)))
            return true
        }
    }

    private func submit() {
        do {
            try apply(input)
        } catch {
            self.error = VaultSession.message(for: error)
        }
    }

    private func readQR(_ image: NSImage?) {
        guard let image else {
            error = "There is no image on the clipboard."
            return
        }
        guard let text = QRCode.read(image) else {
            error = "No QR code found in the image."
            return
        }
        input = text
        submit()
    }

    private func chooseImage() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        readQR(NSImage(contentsOf: url))
    }
}
