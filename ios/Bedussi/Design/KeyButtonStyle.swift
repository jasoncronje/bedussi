import SwiftUI

/// A square key with a hairline edge, or filled white for the main action.
struct KeyButtonStyle: ButtonStyle {
    var isFilled = false
    var height: CGFloat = 64
    var tint = Theme.ink

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(isFilled ? Theme.background : tint)
            .frame(maxWidth: .infinity)
            .frame(height: height)
            .background(isFilled ? tint : tint.opacity(configuration.isPressed ? 0.25 : 0.08), in: .rect(cornerRadius: Theme.corner))
            .overlay {
                RoundedRectangle(cornerRadius: Theme.corner)
                    .stroke(isFilled ? .clear : tint.opacity(0.45), lineWidth: 1)
            }
            .scaleEffect(configuration.isPressed ? 0.96 : 1)
            .animation(.bouncy(duration: 0.25), value: configuration.isPressed)
            .contentShape(.rect)
    }
}
