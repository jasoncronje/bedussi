import BedussiKit
import SwiftUI

/// The Base positions as small drawings of the bed. Tapping one moves the Base there.
struct PresetPicker: View {
    let snapshot: HubSnapshot
    let move: (BasePreset) -> Void

    var body: some View {
        HStack(spacing: 0) {
            ForEach(snapshot.presets.prefix(4)) { preset in
                let isOn = preset.id == snapshot.currentPreset?.id
                Button {
                    move(preset)
                } label: {
                    VStack(spacing: 10) {
                        BaseGlyph(head: preset.head, feet: preset.feet)
                            .stroke(isOn ? Theme.background : Theme.dim, style: StrokeStyle(lineWidth: 2.5, lineCap: .round, lineJoin: .round))
                            .frame(width: 30, height: 14)
                            .frame(width: 64, height: 64)
                            .background(isOn ? Theme.ink : Theme.key, in: .circle)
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
