import BedussiKit
import SwiftUI

/// Minus, the number, plus; what the bed is doing; and the three phases of the night.
/// During a night, minus and plus change the running phase, so the big number
/// and that phase always agree.
struct TemperatureSection: View {
    let profile: Profile
    let state: SideState
    let limits: TemperatureLimits
    let now: Date

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    /// The level tapped to but not yet sent, so fast taps are not lost.
    @State private var pending: Int?
    @State private var limitHits = 0
    @State private var isConfirmingOff = false
    @Environment(BedStore.self) private var store

    private var shown: Int { pending ?? state.targetLevel }
    private var activePhase: NightPhase? { profile.target(at: now)?.phase }
    private var canControl: Bool { profile.isRunning && store.canControl }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                GlassKey(symbol: "minus", label: "Cooler", size: 68) {
                    step(-1)
                }
                Button {
                    if state.isOn {
                        isConfirmingOff = true
                    } else {
                        setPower(true)
                    }
                } label: {
                    Text(state.isOn ? unit.formatted(level: shown) : "Off")
                        .font(.numeral(state.isOn ? 112 : 72, weight: .semibold))
                        .tracking(-3)
                        .frame(height: 124)
                        .minimumScaleFactor(0.5)
                        .lineLimit(1)
                        .foregroundStyle(state.isOn ? Theme.ink : Theme.dim)
                        .contentTransition(.numericText(value: Double(shown)))
                        .animation(.snappy(duration: 0.25), value: shown)
                        .frame(maxWidth: .infinity)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(state.isOn ? "Temperature \(unit.formatted(level: shown))" : "Temperature off")
                .accessibilityHint(state.isOn ? "Turns the bed off" : "Turns the bed on")
                .confirmationDialog("Turn the bed off?", isPresented: $isConfirmingOff, titleVisibility: .visible) {
                    Button("Turn off", role: .destructive) {
                        setPower(false)
                    }
                }
                GlassKey(symbol: "plus", label: "Warmer", size: 68) {
                    step(1)
                }
            }
            .disabled(!canControl)
            .padding(.horizontal, 4)

            status
                .font(.callout.weight(.medium))
                .foregroundStyle(Theme.dim)

            Panel {
                HStack {
                    Caps("Tonight")
                    Spacer()
                    Toggle("Temperature", isOn: Binding(get: { state.isOn }, set: setPower))
                        .labelsHidden()
                        .tint(Theme.cool)
                        .disabled(!canControl)
                }
                .frame(minHeight: 48)
                Hairline()
                phases
                    .padding(.vertical, 16)
            }
            .padding(.top, 24)
        }
        .sensoryFeedback(.selection, trigger: shown)
        .sensoryFeedback(.impact(flexibility: .rigid, intensity: 0.7), trigger: limitHits)
        .sensoryFeedback(.impact(weight: .medium), trigger: state.isOn)
        .task(id: pending) {
            guard let level = pending else { return }
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled else { return }
            commit(level)
            // If the hub never reports this level, stop showing it.
            try? await Task.sleep(for: .seconds(5))
            guard !Task.isCancelled else { return }
            pending = nil
        }
        .onChange(of: state.targetLevel) {
            // Only the hub confirming the latest tap ends the wait. An older
            // confirmation must not throw away taps made since.
            if state.targetLevel == pending {
                pending = nil
            }
        }
    }

    @ViewBuilder
    private var status: some View {
        if store.isOffline {
            Text("Hub offline")
        } else if store.isReadOnly {
            Text(state.isOn ? "Read-only · bed at \(unit.formatted(level: state.currentLevel))" : "Read-only · off")
        } else if profile.isPaused {
            Text("Another profile has this side")
        } else if profile.isAway {
            Text("Away")
        } else if !state.isOn {
            Text("Tap to turn on")
        } else if let until = state.coolFastUntil {
            Text("Cool fast · until \(until, format: .dateTime.hour().minute())")
        } else if state.currentLevel == state.targetLevel {
            Text("Bed at \(unit.formatted(level: state.currentLevel))")
        } else {
            let isCooling = state.currentLevel > state.targetLevel
            Text("\(Text(isCooling ? "Cooling" : "Warming")) · bed at \(unit.formatted(level: state.currentLevel))")
                .contentTransition(.numericText(value: Double(state.currentLevel)))
                .animation(.snappy(duration: 0.25), value: state.currentLevel)
        }
    }

    private var phases: some View {
        NavigationLink(value: Route.temperature) {
            HStack(spacing: 12) {
                ForEach(NightPhase.allCases) { phase in
                    let isOn = phase == activePhase
                    let level = isOn && state.isOn ? shown : profile.night[phase]
                    VStack(alignment: .leading, spacing: 8) {
                        Text(unit.formatted(level: level))
                            .font(.numeral(26))
                            .foregroundStyle(isOn ? Theme.ink : Theme.dim)
                            .contentTransition(.numericText(value: Double(level)))
                        Rectangle()
                            .fill(isOn ? Theme.ink : Theme.line)
                            .frame(height: 3)
                        Text(phase.name)
                            .font(.subheadline)
                            .foregroundStyle(isOn ? Theme.ink : Theme.dim)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .animation(.smooth(duration: 0.35), value: activePhase)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityHint("Opens temperature settings")
    }

    private func setPower(_ isOn: Bool) {
        store.send(.setPower(profile.zone, isOn: isOn))
        if isOn, let level = profile.target(at: now)?.level {
            store.send(.setLevel(profile.zone, level: level))
        }
    }

    private func step(_ direction: Int) {
        // The first tap from off only turns the side on, at the night's level.
        guard state.isOn else {
            setPower(true)
            return
        }
        let next = unit.stepped(level: shown, by: direction, limits: limits)
        if next == shown {
            limitHits += 1
        } else {
            pending = next
        }
    }

    private func commit(_ level: Int) {
        if let phase = activePhase {
            store.save(profile) { $0.night[phase] = level }
        }
        store.send(.setLevel(profile.zone, level: level))
    }
}
