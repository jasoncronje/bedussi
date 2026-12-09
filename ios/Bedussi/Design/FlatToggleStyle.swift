import SwiftUI

/// A switch drawn flat: white when on, an outline when off.
struct FlatToggleStyle: ToggleStyle {
    var tint = Theme.ink

    func makeBody(configuration: Configuration) -> some View {
        Button {
            configuration.isOn.toggle()
        } label: {
            HStack(spacing: 12) {
                configuration.label
                Capsule()
                    .fill(configuration.isOn ? tint : .clear)
                    .stroke(configuration.isOn ? .clear : Theme.edge, lineWidth: 1)
                    .frame(width: 44, height: 26)
                    .overlay(alignment: configuration.isOn ? .trailing : .leading) {
                        Circle()
                            .fill(configuration.isOn ? Theme.background : Theme.faint)
                            .frame(width: 20, height: 20)
                            .padding(3)
                    }
                    .animation(.bouncy(duration: 0.3), value: configuration.isOn)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .sensoryFeedback(.selection, trigger: configuration.isOn)
        .accessibilityAddTraits(.isToggle)
        .accessibilityValue(configuration.isOn ? "On" : "Off")
    }
}

extension ToggleStyle where Self == FlatToggleStyle {
    static var flat: FlatToggleStyle { FlatToggleStyle() }
}
