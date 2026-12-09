import SwiftUI

/// A key that dips while it is held.
struct KeyPressStyle: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .opacity(isEnabled ? 1 : 0.4)
            .scaleEffect(configuration.isPressed ? 0.92 : 1)
            .brightness(configuration.isPressed ? 0.12 : 0)
            .animation(.snappy(duration: 0.15), value: configuration.isPressed)
    }
}
