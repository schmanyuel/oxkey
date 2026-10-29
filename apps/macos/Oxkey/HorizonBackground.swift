import SwiftUI

/// "Horizont": near-black with an orange glow. Locked, the source sits at the top, strong, and
/// drifts slowly, with a faint one from the bottom edge. Once unlocked it sinks to the bottom
/// edge and quiets down, so the vault stays calm. Drift and sinking are off with Reduce Motion.
/// Sits under the lock/vault switch in `OxkeyApp`, so the glow can travel between the two.
struct HorizonBackground: View {
    static let base = Color(red: 0x0E / 255, green: 0x0E / 255, blue: 0x10 / 255)
    static let glow = Color(red: 0xF0 / 255, green: 0x8A / 255, blue: 0x4B / 255)

    let inVault: Bool

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var drift = false

    var body: some View {
        GeometryReader { proxy in
            let width = proxy.size.width
            Self.base
                .overlay {
                    // the bottom source: faint on the unlock screen, the only one in the vault
                    RadialGradient(
                        colors: [Self.glow.opacity(inVault ? 0.28 : 0.10), .clear],
                        center: UnitPoint(x: 0.5, y: 1.1), startRadius: 0, endRadius: width * (inVault ? 0.75 : 0.6)
                    )
                }
                .overlay {
                    // the top source, sinking to the bottom and fading out when unlocked; wider
                    // than the window so the edges stay out of sight while it drifts
                    RadialGradient(
                        colors: [Self.glow.opacity(inVault ? 0 : 0.30), .clear],
                        center: UnitPoint(x: 0.5, y: inVault ? 1.1 : 0), startRadius: 0, endRadius: width * 0.6
                    )
                    .frame(width: width * 1.2)
                    .offset(x: reduceMotion ? 0 : (drift ? 0.04 : -0.04) * width)
                }
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.9), value: inVault)
        .onAppear {
            withAnimation(.easeInOut(duration: 10).repeatForever(autoreverses: true)) { drift = true }
        }
    }
}
