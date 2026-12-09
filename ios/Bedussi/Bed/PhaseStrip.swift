import BedussiKit
import SwiftUI

/// The three phases of the night side by side. Opens the temperature screen.
struct PhaseStrip: View {
    let profile: Profile
    let active: NightPhase?

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale

    var body: some View {
        NavigationLink(value: Route.temperature) {
            HStack(spacing: 0) {
                ForEach(NightPhase.allCases) { phase in
                    let isOn = phase == active
                    VStack(alignment: .leading, spacing: 5) {
                        Text(phase.name)
                            .font(.footnote)
                            .foregroundStyle(isOn ? Theme.ink : Theme.faint)
                        Text(unit.formatted(level: profile.night[phase]))
                            .font(.title2.weight(.light))
                            .monospacedDigit()
                            .foregroundStyle(isOn ? Theme.ink : Theme.dim)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 14)
                    .overlay(alignment: .top) {
                        Rectangle()
                            .fill(isOn ? Theme.ink : Theme.line)
                            .frame(height: 1)
                    }
                }
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityHint("Opens temperature settings")
    }
}
