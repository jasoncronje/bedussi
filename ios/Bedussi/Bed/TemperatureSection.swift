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
    /// The level just set and not yet confirmed by the hub; the bed screen's
    /// sky follows it too.
    @Binding var pending: Int?
    @State private var limitHits = 0
    @State private var isConfirmingOff = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.layoutDirection) private var layoutDirection
    @Environment(BedStore.self) private var store

    private var shown: Int { pending ?? state.targetLevel }
    /// The hub's running phase when it serves one: it follows sleep and early
    /// starts, which the clock can't see.
    private var activePhase: NightPhase? {
        store.snapshot.map { $0.phase(of: profile, at: now) } ?? profile.target(at: now)?.phase
    }
    /// Set when tonight started before its bedtime.
    private var earlyStart: NightStart.EarlyStart? {
        store.snapshot?.nightStart?.earlyStart(of: profile, at: now)
    }
    private var canControl: Bool { profile.isRunning && store.canControl }

    var body: some View {
        VStack(spacing: 0) {
            controls
                .frame(maxWidth: .infinity, minHeight: 124)
                .disabled(!canControl)
                .padding(.horizontal, 4)

            status
                .font(.callout.weight(.medium))
                .foregroundStyle(Theme.dim)
                .animation(.smooth(duration: 0.2), value: state.isOn)

            Panel {
                SectionHeader(title: "Tonight", route: .temperature)
                phases
                    .padding(.bottom, earlyStart == nil ? 12 : 8)
                if let earlyStart {
                    EarlyStartRow(earlyStart: earlyStart)
                        .padding(.bottom, 12)
                }
            }
            .padding(.top, 12)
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
        .onChange(of: state.isOn) {
            if !state.isOn {
                isConfirmingOff = false
            }
        }
        .onChange(of: state.targetLevel) {
            // Only the hub confirming the latest tap ends the wait. An older
            // confirmation must not throw away taps made since.
            if state.targetLevel == pending {
                pending = nil
            }
        }
    }

    private var controls: some View {
        let inset: CGFloat = state.isOn || reduceMotion ? 0 : 32
        let leadingOffset = layoutDirection == .leftToRight ? inset : -inset

        // Keep both layers centered so a quick reversal continues from the current position.
        return ZStack {
            HStack {
                GlassKey(symbol: "minus", label: "Cooler", size: 68) {
                    step(-1)
                }
                .offset(x: leadingOffset)
                Button {
                    isConfirmingOff = true
                } label: {
                    Text(unit.formatted(level: shown))
                        .font(.numeral(112, weight: .semibold))
                        .tracking(-3)
                        .frame(height: 124)
                        .minimumScaleFactor(0.5)
                        .lineLimit(1)
                        .foregroundStyle(Theme.ink)
                        .contentTransition(.numericText(value: Double(shown)))
                        .animation(.snappy(duration: 0.25), value: shown)
                        .frame(maxWidth: .infinity)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Temperature \(unit.formatted(level: shown))")
                .accessibilityHint("Turns the bed off")
                .confirmationDialog("Turn the bed off?", isPresented: $isConfirmingOff, titleVisibility: .visible) {
                    Button("Turn off", role: .destructive) {
                        setPower(false)
                    }
                }
                GlassKey(symbol: "plus", label: "Warmer", size: 68) {
                    step(1)
                }
                .offset(x: -leadingOffset)
            }
            .scaleEffect(state.isOn || reduceMotion ? 1 : 0.92)
            .opacity(state.isOn ? 1 : 0)
            .allowsHitTesting(state.isOn)
            .accessibilityHidden(!state.isOn)

            Button {
                setPower(true)
            } label: {
                Image(systemName: "power")
                    .font(.system(size: 40, weight: .medium))
                    .foregroundStyle(Theme.ink)
                    .frame(width: 94, height: 94)
                    .glassEffect(.regular, in: .circle)
                    .padding(6)
                    .background(Theme.ink.opacity(0.05), in: Circle())
                    .overlay(Circle().strokeBorder(Theme.line))
                    .contentShape(.circle)
            }
            .buttonStyle(KeyPressStyle())
            .accessibilityLabel("Turn the bed on")
            .scaleEffect(state.isOn && !reduceMotion ? 1.1 : 1)
            .opacity(state.isOn ? 0 : 1)
            .allowsHitTesting(!state.isOn)
            .accessibilityHidden(state.isOn)
        }
        .animation(reduceMotion ? .smooth(duration: 0.2) : .snappy(duration: 0.25), value: state.isOn)
    }

    @ViewBuilder
    private var status: some View {
        if store.isOffline {
            Text("Hub offline")
        } else if store.isReadOnly {
            Text(state.isOn ? "Read-only · bed at \(unit.formatted(level: state.currentLevel))" : "Read-only · off")
        } else if profile.isPaused {
            Text("Paused")
        } else if profile.isAway {
            Text("Away")
        } else if state.isOn, let until = state.coolFastUntil {
            Text("Cool fast · until \(until, format: .dateTime.hour().minute())")
        } else if state.isOn, state.currentLevel != shown {
            let isCooling = state.currentLevel > shown
            Text("\(Text(isCooling ? "Cooling" : "Warming")) · bed at \(unit.formatted(level: state.currentLevel))")
                .contentTransition(.numericText(value: Double(state.currentLevel)))
                .animation(.snappy(duration: 0.25), value: state.currentLevel)
        } else {
            // Keep Tonight in place as power and temperature change.
            Text(verbatim: " ").hidden()
        }
    }

    private var phases: some View {
        let bedtimeLevel = profile.startLevel(at: now)
        return NavigationLink(value: Route.temperature) {
            HStack(spacing: 12) {
                ForEach(NightPhase.allCases) { phase in
                    let isOn = phase == activePhase
                    let scheduled = phase == .bedtime ? bedtimeLevel : profile.night[phase]
                    let level = isOn && state.isOn ? shown : scheduled
                    TonightColumn(title: phase.name, isActive: isOn) {
                        Text(unit.formatted(level: level))
                            .contentTransition(.numericText(value: Double(level)))
                    }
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
        if isOn {
            for command in HubCommand.powerOn(profile, phase: activePhase) {
                store.send(command)
            }
        } else {
            store.send(.setPower(profile.zone, isOn: false))
        }
    }

    private func step(_ direction: Int) {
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

extension NightStart.Reason {
    /// Why tonight started before its bedtime, under "Started early".
    var detail: String {
        switch self {
        case .turnedOn: "Turned on while you were in bed"
        case .inBed: "You got into bed"
        }
    }

    var symbol: String {
        switch self {
        case .turnedOn: "power"
        case .inBed: "bed.double.fill"
        }
    }
}

/// Tonight began before bedtime: what started it, and when.
private struct EarlyStartRow: View {
    let earlyStart: NightStart.EarlyStart

    var body: some View {
        VStack(spacing: 12) {
            Rectangle()
                .fill(Theme.line)
                .frame(height: 1)
            HStack(spacing: 12) {
                Image(systemName: earlyStart.reason.symbol)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(Theme.night)
                    .frame(width: 34, height: 34)
                    .background(Theme.night.opacity(0.18), in: .circle)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Started early")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(Theme.ink)
                    Text(earlyStart.reason.detail)
                        .font(.footnote)
                        .foregroundStyle(Theme.dim)
                }
                Spacer(minLength: 8)
                Text(earlyStart.start, format: .dateTime.hour().minute())
                    .font(.numeral(20))
                    .monospacedDigit()
                    .foregroundStyle(Theme.ink)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

struct TonightColumn<Value: View>: View {
    let title: String
    var isActive = false
    @ViewBuilder var value: Value

    var body: some View {
        VStack(spacing: 8) {
            value
                .font(.numeral(26))
                .lineLimit(1)
                .minimumScaleFactor(0.65)
                .frame(minHeight: 32)
            Rectangle()
                .fill(isActive ? Theme.ink : Theme.line)
                .frame(height: 3)
            Text(title)
                .font(.subheadline)
                .lineLimit(1)
                .minimumScaleFactor(0.75)
        }
        .foregroundStyle(isActive ? Theme.ink : Theme.dim)
        .frame(maxWidth: .infinity)
    }
}
