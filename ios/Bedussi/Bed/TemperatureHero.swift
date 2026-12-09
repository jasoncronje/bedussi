import BedussiKit
import SwiftUI

/// The one big number, what the bed is doing about it, and minus and plus.
struct TemperatureHero: View {
    let profile: Profile
    let state: SideState
    let limits: TemperatureLimits

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @Environment(BedStore.self) private var store

    var body: some View {
        VStack(spacing: 0) {
            Caps(profile.zone.name)
            Button {
                store.send(.setPower(profile.zone, isOn: !state.isOn))
            } label: {
                Text(unit.formatted(level: state.targetLevel))
                    .font(.system(size: 120, weight: .ultraLight))
                    .monospacedDigit()
                    .tracking(-4)
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .foregroundStyle(state.isOn ? Theme.ink : Theme.faint)
                    .contentTransition(.numericText(value: Double(state.targetLevel)))
                    .animation(.snappy, value: state.targetLevel)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Temperature \(unit.formatted(level: state.targetLevel)), \(state.isOn ? "on" : "off")")
            .accessibilityHint(state.isOn ? "Turns your side off" : "Turns your side on")

            status
                .font(.subheadline)
                .padding(.top, 2)

            HStack(spacing: 10) {
                Button {
                    step(-1)
                } label: {
                    Image(systemName: "minus")
                        .font(.title2.weight(.light))
                }
                .accessibilityLabel("Cooler")
                Button {
                    step(1)
                } label: {
                    Image(systemName: "plus")
                        .font(.title2.weight(.light))
                }
                .accessibilityLabel("Warmer")
            }
            .buttonStyle(KeyButtonStyle())
            .sensoryFeedback(.selection, trigger: state.targetLevel)
            .padding(.top, 28)
        }
    }

    @ViewBuilder
    private var status: some View {
        if !state.isOn {
            Text("Off · tap the number to turn on")
                .foregroundStyle(Theme.dim)
        } else {
            let word = state.currentLevel > state.targetLevel ? "Cooling" : state.currentLevel < state.targetLevel ? "Warming" : "Holding"
            let color = word == "Cooling" ? Theme.cool : word == "Warming" ? Theme.warm : Theme.dim
            Text("\(Text(word).foregroundStyle(color)) · bed is at \(unit.formatted(level: state.currentLevel))")
                .foregroundStyle(Theme.dim)
        }
    }

    private func step(_ direction: Int) {
        if !state.isOn {
            store.send(.setPower(profile.zone, isOn: true))
        }
        store.send(.setLevel(profile.zone, level: unit.stepped(level: state.targetLevel, by: direction, limits: limits)))
    }
}
