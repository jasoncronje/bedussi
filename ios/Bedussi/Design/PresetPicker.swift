import BedussiKit
import SwiftUI

/// The Base positions as keys, each with its symbol. Tapping one moves the Base there.
struct PresetPicker: View {
    let snapshot: HubSnapshot
    let move: (BasePreset) -> Void

    var body: some View {
        HStack(spacing: 8) {
            ForEach(snapshot.presets.prefix(4)) { preset in
                let isOn = preset.id == snapshot.currentPreset?.id
                Button {
                    move(preset)
                } label: {
                    VStack(spacing: 10) {
                        Image(systemName: preset.icon)
                            .font(.title3)
                            .foregroundStyle(isOn ? Theme.background : Theme.ink)
                            .accessibilityHidden(true)
                            .frame(maxWidth: .infinity, minHeight: 52)
                            .background(isOn ? Theme.ink : Theme.key, in: .rect(cornerRadius: 10))
                        Text(preset.name)
                            .font(.subheadline.weight(isOn ? .semibold : .regular))
                            .foregroundStyle(isOn ? Theme.ink : Theme.dim)
                    }
                    .frame(maxWidth: .infinity)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(preset.name)
                .accessibilityAddTraits(isOn ? .isSelected : [])
            }
        }
        .animation(.smooth(duration: 0.35), value: snapshot.currentPreset?.id)
        .sensoryFeedback(.impact(weight: .light), trigger: snapshot.currentPreset?.id)
    }
}
