import SwiftUI
import WeakboxKit

/// Popover of the entry editor: settings, a live preview, and "Use Password" to fill the field.
/// The settings are remembered across launches; generated passwords never are.
struct PasswordGeneratorView: View {
    let onUse: (String) -> Void

    enum Mode: String { case characters, words }

    @AppStorage("generator.mode") private var mode = Mode.characters
    @AppStorage("generator.length") private var length = 20.0
    @AppStorage("generator.lowercase") private var lowercase = true
    @AppStorage("generator.uppercase") private var uppercase = true
    @AppStorage("generator.digits") private var digits = true
    @AppStorage("generator.symbols") private var symbols = true
    @AppStorage("generator.excludeAmbiguous") private var excludeAmbiguous = false
    @AppStorage("generator.words") private var words = 5
    @AppStorage("generator.separator") private var separator = "-"

    @State private var generated: GeneratedPassword?
    @State private var error: String?

    /// Changes whenever a setting changes, to regenerate the preview.
    private var settings: String {
        "\(mode) \(Int(length)) \(lowercase) \(uppercase) \(digits) \(symbols) \(excludeAmbiguous) \(words) \(separator)"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Picker("Type", selection: $mode) {
                Text("Characters").tag(Mode.characters)
                Text("Words").tag(Mode.words)
            }
            .pickerStyle(.segmented)
            .labelsHidden()

            HStack(alignment: .top) {
                Text(generated?.password ?? " ")
                    .font(.body.monospaced())
                    .textSelection(.enabled)
                    .lineLimit(4)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Button(action: regenerate) { Image(systemName: "arrow.clockwise") }
                    .buttonStyle(.borderless)
                    .help("Generate Another")
            }
            .padding(8)
            .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 6))

            if let error {
                Label(error, systemImage: "exclamationmark.triangle.fill").foregroundStyle(.red).font(.callout)
            } else if let bits = generated?.entropyBits {
                Text(strength(bits)).font(.callout).foregroundStyle(.secondary)
            }

            Form {
                switch mode {
                case .characters:
                    LabeledContent("Length: \(Int(length))") {
                        Slider(value: $length, in: 8...64, step: 1)
                    }
                    Toggle("Lowercase (a–z)", isOn: $lowercase)
                    Toggle("Uppercase (A–Z)", isOn: $uppercase)
                    Toggle("Digits (0–9)", isOn: $digits)
                    Toggle("Symbols (!#$…)", isOn: $symbols)
                    Toggle("Avoid look-alikes (I l 1 O 0 o)", isOn: $excludeAmbiguous)
                case .words:
                    Stepper("Words: \(words)", value: $words, in: 3...12)
                    TextField("Separator", text: $separator)
                }
            }

            HStack {
                Spacer()
                Button("Use Password") { generated.map { onUse($0.password) } }
                    .keyboardShortcut(.defaultAction)
                    .disabled(generated == nil)
            }
        }
        .padding(16)
        .frame(width: 340)
        .onChange(of: settings, initial: true) { regenerate() }
    }

    private func regenerate() {
        do {
            switch mode {
            case .characters:
                generated = try generatePassword(options: PasswordOptions(
                    length: UInt32(length), lowercase: lowercase, uppercase: uppercase,
                    digits: digits, symbols: symbols, excludeAmbiguous: excludeAmbiguous))
            case .words:
                generated = try generatePassphrase(words: UInt32(words), separator: separator)
            }
            error = nil
        } catch {
            generated = nil
            self.error = VaultSession.message(for: error)
        }
    }

    private func strength(_ bits: Double) -> String {
        let label = bits < 60 ? "Weak" : bits < 80 ? "Fair" : bits < 100 ? "Strong" : "Very strong"
        return "\(label) · \(Int(bits)) bits"
    }
}
