import SwiftUI

/// A square key with a hairline edge, or filled white for the main action.
struct KeyButtonStyle: ButtonStyle {
    var isFilled = false
    var height: CGFloat = 64

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(isFilled ? Theme.background : Theme.ink)
            .frame(maxWidth: .infinity)
            .frame(height: height)
            .background(isFilled ? Theme.ink : .clear, in: .rect(cornerRadius: Theme.corner))
            .overlay {
                RoundedRectangle(cornerRadius: Theme.corner)
                    .stroke(isFilled ? .clear : Theme.edge, lineWidth: 1)
            }
            .opacity(configuration.isPressed ? 0.5 : 1)
            .contentShape(.rect)
    }
}
