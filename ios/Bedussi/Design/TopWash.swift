import SwiftUI

/// A still wash of the temperature's colour behind the top of a screen.
struct TopWash: View {
    let tint: Color

    var body: some View {
        LinearGradient(colors: [tint.opacity(0.22), tint.opacity(0)], startPoint: .top, endPoint: UnitPoint(x: 0.5, y: 0.45))
            .background(Theme.background)
            .ignoresSafeArea()
            .animation(.easeInOut(duration: 1), value: tint)
    }
}
