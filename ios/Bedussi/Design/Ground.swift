import SwiftUI

/// The colour the whole screen stands on: deep in dark mode, pale in light mode.
struct Ground: View {
    let tint: Color

    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let isDark = colorScheme == .dark
        ZStack {
            Theme.background
            LinearGradient(
                colors: [tint.opacity(isDark ? 0.62 : 0.5), tint.opacity(isDark ? 0.22 : 0.2), tint.opacity(isDark ? 0.06 : 0.08)],
                startPoint: .top,
                endPoint: .bottom
            )
            RadialGradient(colors: [tint.opacity(isDark ? 0.45 : 0.35), .clear], center: UnitPoint(x: 0.15, y: 0.05), startRadius: 0, endRadius: 420)
        }
        .ignoresSafeArea()
        .animation(.easeInOut(duration: 1), value: tint)
    }
}
