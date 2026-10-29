import SwiftUI

/// "Horizont": near-black with an orange glow from the top that drifts slowly, and a faint one
/// from the bottom edge. Still with Reduce Motion.
struct HorizonBackground: View {
    static let base = Color(red: 0x0E / 255, green: 0x0E / 255, blue: 0x10 / 255)
    static let glow = Color(red: 0xF0 / 255, green: 0x8A / 255, blue: 0x4B / 255)

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var drift = false

    var body: some View {
        GeometryReader { proxy in
            let width = proxy.size.width
            Self.base
                .overlay {
                    RadialGradient(
                        colors: [Self.glow.opacity(0.10), .clear],
                        center: UnitPoint(x: 0.5, y: 1.1), startRadius: 0, endRadius: width * 0.6
                    )
                }
                .overlay {
                    // wider than the window so the edges stay out of sight while it drifts
                    RadialGradient(
                        colors: [Self.glow.opacity(0.30), .clear],
                        center: .top, startRadius: 0, endRadius: width * 0.6
                    )
                    .frame(width: width * 1.2)
                    .offset(x: reduceMotion ? 0 : (drift ? 0.04 : -0.04) * width)
                }
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
        .onAppear {
            withAnimation(.easeInOut(duration: 10).repeatForever(autoreverses: true)) { drift = true }
        }
    }
}
