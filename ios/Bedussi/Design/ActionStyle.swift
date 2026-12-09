import SwiftUI

/// A word that does something, on the right of a row.
struct ActionStyle: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(isEnabled ? Theme.ink : Theme.faint)
            .padding(.horizontal, 14)
            .frame(minHeight: 34)
            .background(Theme.key, in: .rect(cornerRadius: 8))
            .opacity(configuration.isPressed ? 0.6 : 1)
            .frame(minHeight: 44)
            .contentShape(.rect)
    }
}
