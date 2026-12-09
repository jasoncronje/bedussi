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
                colors: [tint.opacity(isDark ? 0.36 : 0.3), tint.opacity(isDark ? 0.08 : 0.1), tint.opacity(isDark ? 0 : 0.04)],
                startPoint: .top,
                endPoint: UnitPoint(x: 0.5, y: 0.75)
            )
            RadialGradient(colors: [tint.opacity(isDark ? 0.22 : 0.18), .clear], center: UnitPoint(x: 0.15, y: 0.05), startRadius: 0, endRadius: 420)
        }
        .ignoresSafeArea()
        .animation(.easeInOut(duration: 1), value: tint)
    }
}
