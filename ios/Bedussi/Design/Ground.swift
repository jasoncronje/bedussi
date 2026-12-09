import SwiftUI

/// What every screen sits on: a slow sky of drifting colour, coloured by
/// the mood (how cool or warm the bed is set). A change of mood crosses
/// over a second.
struct Ground: View {
    var mood = Mood.neutral

    var body: some View {
        Sky(warmth: mood.warmth, night: mood.night, strength: mood.strength)
            .ignoresSafeArea()
            .animation(.easeInOut(duration: 1), value: mood)
            .accessibilityHidden(true)
    }
}
