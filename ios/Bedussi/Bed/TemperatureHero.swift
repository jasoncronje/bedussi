import BedussiKit
import SwiftUI

/// The one big number, what the bed is doing about it, and minus and plus.
struct TemperatureHero: View {
    let profile: Profile
    let state: SideState
    let limits: TemperatureLimits

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @State private var isBreathing = false
    @Environment(BedStore.self) private var store
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var tint: Color {
        guard state.isOn else { return Theme.faint }
        return state.targetLevel > 0 ? Theme.warm : state.targetLevel < 0 ? Theme.cool : Theme.ink
    }

    private var isChanging: Bool {
        state.isOn && state.currentLevel != state.targetLevel
    }

    var body: some View {
        VStack(spacing: 0) {
            Button {
                store.send(.setPower(profile.zone, isOn: !state.isOn))
            } label: {
                Text(unit.formatted(level: state.targetLevel))
                    .font(.system(size: 128, weight: .thin, design: .rounded))
                    .monospacedDigit()
                    .tracking(-4)
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .foregroundStyle(LinearGradient(colors: [Theme.ink, tint], startPoint: .top, endPoint: .bottom))
                    .contentTransition(.numericText(value: Double(state.targetLevel)))
                    .shadow(color: tint.opacity(isBreathing ? 0.7 : 0.25), radius: isBreathing ? 34 : 14)
                    .opacity(state.isOn ? 1 : 0.45)
                    .animation(.snappy, value: state.targetLevel)
                    .animation(.easeInOut(duration: 0.5), value: state.isOn)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Temperature \(unit.formatted(level: state.targetLevel)), \(state.isOn ? "on" : "off")")
            .accessibilityHint(state.isOn ? "Turns your side off" : "Turns your side on")

            status
                .font(.subheadline.weight(.medium))
                .padding(.top, 2)

            HStack(spacing: 10) {
                Button {
                    step(-1)
                } label: {
                    Image(systemName: "snowflake")
                        .font(.title2)
                }
                .buttonStyle(KeyButtonStyle(tint: Theme.cool))
                .accessibilityLabel("Cooler")
                Button {
                    step(1)
                } label: {
                    Image(systemName: "flame.fill")
                        .font(.title2)
                }
                .buttonStyle(KeyButtonStyle(tint: Theme.warm))
                .accessibilityLabel("Warmer")
            }
            .sensoryFeedback(.impact(weight: .light), trigger: state.targetLevel)
            .padding(.top, 26)
        }
        .onAppear {
            guard !reduceMotion else { return }
            withAnimation(.easeInOut(duration: 2.4).repeatForever(autoreverses: true)) {
                isBreathing = true
            }
        }
    }

    @ViewBuilder
    private var status: some View {
        if !state.isOn {
            Label("Off", systemImage: "power")
                .foregroundStyle(Theme.dim)
        } else {
            let isCooling = state.currentLevel > state.targetLevel
            HStack(spacing: 6) {
                Image(systemName: isChanging ? (isCooling ? "snowflake" : "flame.fill") : "checkmark.circle.fill")
                    .symbolEffect(.pulse, isActive: isChanging)
                    .foregroundStyle(isChanging ? (isCooling ? Theme.cool : Theme.warm) : Theme.elevation)
                Text("Bed \(unit.formatted(level: state.currentLevel))")
                    .monospacedDigit()
                    .contentTransition(.numericText(value: Double(state.currentLevel)))
                    .animation(.snappy, value: state.currentLevel)
                    .foregroundStyle(Theme.dim)
            }
            .accessibilityElement(children: .combine)
            .accessibilityLabel("\(isChanging ? (isCooling ? "Cooling" : "Warming") : "Holding"), bed is at \(unit.formatted(level: state.currentLevel))")
        }
    }

    private func step(_ direction: Int) {
        if !state.isOn {
            store.send(.setPower(profile.zone, isOn: true))
        }
        store.send(.setLevel(profile.zone, level: unit.stepped(level: state.targetLevel, by: direction, limits: limits)))
    }
}
