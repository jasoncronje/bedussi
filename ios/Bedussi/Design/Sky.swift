import SwiftUI

/// The drifting sky in the colours of a mood. Animatable, so a change of
/// mood crosses from one sky's colours to the next.
struct Sky: View, Animatable {
    var warmth: Double
    var night: Double

    @Environment(\.colorScheme) private var colorScheme

    var animatableData: AnimatablePair<Double, Double> {
        get { AnimatablePair(warmth, night) }
        set {
            warmth = newValue.first
            night = newValue.second
        }
    }

    var body: some View {
        let isDark = colorScheme == .dark
        SkyLayer(colors: SkyPalette.colors(warmth: warmth, night: night, isDark: isDark), grain: isDark ? 0.3 : 0.12)
    }
}
