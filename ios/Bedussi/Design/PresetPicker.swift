import BedussiKit
import SwiftUI

/// The Base positions as small drawings of the bed. Tapping one moves the Base there.
struct PresetPicker: View {
    let snapshot: HubSnapshot
    let move: (BasePreset) -> Void

    var body: some View {
        HStack(spacing: 12) {
            ForEach(snapshot.presets.prefix(4)) { preset in
                let isOn = preset.id == snapshot.currentPreset?.id
                Button {
                    move(preset)
                } label: {
                    VStack(alignment: .leading, spacing: 8) {
                        BaseGlyph(head: preset.head, feet: preset.feet)
                            .stroke(isOn ? Theme.ink : Theme.faint, style: StrokeStyle(lineWidth: 2, lineCap: .round, lineJoin: .round))
                            .frame(width: 44, height: 26)
                        Rectangle()
                            .fill(isOn ? Theme.ink : Theme.line)
                            .frame(height: 2)
                        Text(preset.name)
                            .font(.footnote)
                            .foregroundStyle(isOn ? Theme.ink : Theme.dim)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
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
