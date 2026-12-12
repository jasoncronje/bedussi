import SwiftUI

/// The drifting sky in the colours of a mood. Animatable, so a change of
/// mood crosses from one sky's colours to the next.
struct Sky: View, Animatable {
    var warmth: Double
    var night: Double
    var strength: Double

    @Environment(\.colorScheme) private var colorScheme

    var animatableData: AnimatablePair<Double, AnimatablePair<Double, Double>> {
        get { AnimatablePair(warmth, AnimatablePair(night, strength)) }
        set {
            warmth = newValue.first
            night = newValue.second.first
            strength = newValue.second.second
        }
    }

    var body: some View {
        let isDark = colorScheme == .dark
        SkyLayer(colors: SkyPalette.colors(warmth: warmth, night: night, strength: strength, isDark: isDark), grain: Float(strength) * (isDark ? 0.10 : 0.05))
    }
}
