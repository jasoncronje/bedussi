import BedussiKit
import SwiftUI

/// The three phases of the night side by side. Opens the temperature screen.
struct PhaseStrip: View {
    let profile: Profile
    let active: NightPhase?

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale

    var body: some View {
        NavigationLink(value: Route.temperature) {
            HStack(spacing: 8) {
                ForEach(NightPhase.allCases) { phase in
                    let isOn = phase == active
                    let level = profile.night[phase]
                    let tint = level > 0 ? Theme.warm : level < 0 ? Theme.cool : Theme.ink
                    VStack(spacing: 6) {
                        Image(systemName: phase.symbol)
                            .font(.title3)
                            .symbolRenderingMode(.hierarchical)
                            .foregroundStyle(isOn ? tint : Theme.faint)
                            .symbolEffect(.pulse, isActive: isOn)
                        Text(unit.formatted(level: level))
                            .font(.title2.weight(.medium))
                            .fontDesign(.rounded)
                            .monospacedDigit()
                            .foregroundStyle(isOn ? Theme.ink : Theme.dim)
                        Text(phase.name)
                            .font(.caption)
                            .foregroundStyle(isOn ? Theme.ink : Theme.faint)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 12)
                    .background(isOn ? tint.opacity(0.14) : Color.white.opacity(0.04), in: .rect(cornerRadius: Theme.corner))
                    .overlay(alignment: .bottom) {
                        Rectangle()
                            .fill(isOn ? tint : .clear)
                            .frame(height: 2)
                            .clipShape(.rect(cornerRadius: 1))
                    }
                }
            }
            .animation(.snappy, value: active)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityHint("Opens temperature settings")
    }
}
