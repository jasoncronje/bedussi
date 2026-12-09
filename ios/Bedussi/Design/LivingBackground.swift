import SwiftUI

/// The ground behind a screen: a slow drift of the colour of what the bed is doing.
struct LivingBackground: View {
    let tint: Color

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 20, paused: reduceMotion)) { context in
            let time = context.date.timeIntervalSinceReferenceDate
            let a = Float(sin(time / 5)) * 0.12
            let b = Float(cos(time / 7)) * 0.12
            MeshGradient(
                width: 3,
                height: 3,
                points: [
                    [0, 0], [0.5 + a, 0], [1, 0],
                    [0, 0.42 + b], [0.5 - b, 0.36 + a], [1, 0.42 - a],
                    [0, 1], [0.5, 1], [1, 1],
                ],
                colors: [
                    tint.opacity(0.55), tint.opacity(0.32), tint.opacity(0.5),
                    tint.opacity(0.18), tint.opacity(0.26), tint.opacity(0.12),
                    .clear, .clear, .clear,
                ]
            )
        }
        .background(Theme.background)
        .ignoresSafeArea()
        .animation(.easeInOut(duration: 1.2), value: tint)
    }
}
