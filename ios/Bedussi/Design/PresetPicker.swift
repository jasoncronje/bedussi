import BedussiKit
import SwiftUI

/// The Base positions as small drawings of the bed. Tapping one moves the Base there.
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
                    VStack(spacing: 8) {
                        BaseGlyph(head: preset.head, feet: preset.feet)
                            .stroke(isOn ? Theme.elevation : Theme.faint, style: StrokeStyle(lineWidth: 2.5, lineCap: .round, lineJoin: .round))
                            .frame(width: 44, height: 26)
                        Text(preset.name)
                            .font(.footnote.weight(isOn ? .semibold : .regular))
                            .foregroundStyle(isOn ? Theme.ink : Theme.dim)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 10)
                    .background(isOn ? Theme.elevation.opacity(0.12) : .clear, in: .rect(cornerRadius: Theme.corner))
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(preset.name)
                .accessibilityAddTraits(isOn ? .isSelected : [])
            }
        }
        .animation(.snappy, value: snapshot.currentPreset?.id)
        .sensoryFeedback(.impact, trigger: snapshot.currentPreset?.id)
    }
}
