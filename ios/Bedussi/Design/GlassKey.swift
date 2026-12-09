import SwiftUI

/// A round glass key holding one symbol: minus, plus, play.
struct GlassKey: View {
    let symbol: String
    let label: String
    var size: CGFloat = 64
    var repeats = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: size * 0.34, weight: .medium))
                .contentTransition(.symbolEffect(.replace))
                .foregroundStyle(Theme.ink)
                .frame(width: size, height: size)
        }
        .buttonStyle(KeyPressStyle())
        .glassEffect(.regular.interactive(), in: .rect(cornerRadius: 12))
        .buttonRepeatBehavior(repeats ? .enabled : .disabled)
        .accessibilityLabel(label)
    }
}
