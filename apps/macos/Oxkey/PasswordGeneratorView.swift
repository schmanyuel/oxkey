import SwiftUI
import OxkeyKit

/// The generator settings as `PasswordGeneratorView` stores them (same keys and defaults), for
/// generating without the view: the browser extension's "Generate password".
struct GeneratorSettings {
    enum Kind: String { case password, passphrase }

    var length = 20.0
    var lowercase = true
    var uppercase = true
    var digits = true
    var symbols = true
    var excludeAmbiguous = false
    var words = 5
    var separator = "-"

    static func load(_ defaults: UserDefaults) -> GeneratorSettings {
        var s = GeneratorSettings()
        func read<T>(_ key: String, _ value: inout T) {
            if let stored = defaults.object(forKey: "generator.\(key)") as? T { value = stored }
        }
        read("length", &s.length)
        read("lowercase", &s.lowercase)
        read("uppercase", &s.uppercase)
        read("digits", &s.digits)
        read("symbols", &s.symbols)
        read("excludeAmbiguous", &s.excludeAmbiguous)
        read("words", &s.words)
        read("separator", &s.separator)
        return s
    }

    func generated(_ kind: Kind) throws -> GeneratedPassword {
        switch kind {
        case .password:
            try generatePassword(options: PasswordOptions(
                // clamped: a hand-edited setting must not crash the app; the core rejects bad values
                length: UInt32(clamping: Int(exactly: length.rounded()) ?? 0), lowercase: lowercase, uppercase: uppercase,
                digits: digits, symbols: symbols, excludeAmbiguous: excludeAmbiguous))
        case .passphrase:
            try generatePassphrase(words: UInt32(clamping: words), separator: separator)
        }
    }

    func generate(_ kind: Kind) throws -> String {
        try generated(kind).password
    }
}

/// Settings, a live preview, and "Use Password" to fill the field (popover of the entry editor).
/// Without `onUse` (the Password Generator window) there is no "Use Password" button.
/// The settings are remembered across launches; generated passwords never are.
struct PasswordGeneratorView: View {
    let onUse: ((String) -> Void)?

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

            if let onUse {
                HStack {
                    Spacer()
                    Button("Use Password") { generated.map { onUse($0.password) } }
                        .keyboardShortcut(.defaultAction)
                        .disabled(generated == nil)
                }
            }
        }
        .padding(16)
        .frame(width: 340)
        .onChange(of: settings, initial: true) { regenerate() }
    }

    private func regenerate() {
        let settings = GeneratorSettings(
            length: length, lowercase: lowercase, uppercase: uppercase, digits: digits, symbols: symbols,
            excludeAmbiguous: excludeAmbiguous, words: words, separator: separator)
        do {
            generated = try settings.generated(mode == .characters ? .password : .passphrase)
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
