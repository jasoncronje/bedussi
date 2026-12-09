import BedussiKit
import SwiftUI

extension VibrationPattern {
    var name: String {
        switch self {
        case .rise: "Gradual"
        case .double: "Heavy"
        }
    }
}

/// Vibration strength as three steps over the hub's 1–100.
enum VibrationStrength: Int, CaseIterable {
    case low = 25
    case medium = 50
    case high = 100

    init(intensity: Int) {
        switch intensity {
        case ..<38: self = .low
        case ..<75: self = .medium
        default: self = .high
        }
    }

    var name: String {
        switch self {
        case .low: "Low"
        case .medium: "Medium"
        case .high: "High"
        }
    }
}

extension Alarm {
    /// The alarm's volume, or the speaker's (rounded to the slider's steps)
    /// until it has its own.
    func soundVolume(speaker: Int) -> Int {
        soundVolume ?? min(100, max(10, Int((Double(speaker) / 10).rounded()) * 10))
    }
}

/// The alarm's sound: none, a tone or Chimes, and its volume.
struct AlarmSoundPage: View {
    let snapshot: HubSnapshot
    let zone: Zone
    @Binding var alarm: Alarm

    var body: some View {
        Screen(title: "Sound") {
            Panel {
                row(id: nil, title: "None", showsLine: false)
                ForEach(choices, id: \.id) { sound in
                    row(id: sound.id, title: sound.name, showsLine: true)
                }
                if snapshot.alarmSounds.isEmpty {
                    Row(title: "No speaker", subtitle: "Sounds show here when the Base speaker is connected.")
                }
            }
            if !snapshot.alarmSounds.isEmpty {
                SectionLabel("Your tones")
                CustomTonesPanel(tones: snapshot.customTones, fallbackID: snapshot.alarmSounds.first?.id, soundID: $alarm.soundID)
            }
            if alarm.soundID != nil {
                Panel {
                    let volume = alarm.soundVolume(speaker: snapshot.speaker.volume)
                    HStack {
                        Text("Volume")
                            .foregroundStyle(Theme.ink)
                        Spacer()
                        Text("\(volume)%")
                            .font(.numeral(20))
                            .foregroundStyle(Theme.dim)
                            .contentTransition(.numericText(value: Double(volume)))
                    }
                    .padding(.top, 16)
                    Slider(
                        value: Binding(get: { Double(volume) }, set: { alarm.soundVolume = Int($0) }),
                        in: 10...100,
                        step: 10
                    ) {
                        Text("Volume")
                    } minimumValueLabel: {
                        Text("Quiet").font(.caption).foregroundStyle(Theme.dim)
                    } maximumValueLabel: {
                        Text("Loud").font(.caption).foregroundStyle(Theme.dim)
                    }
                    .tint(Theme.cool)
                    .padding(.bottom, 12)
                }
                .padding(.top, 16)
            }
            // The sound alone, without the vibration.
            AlarmTryIt(alarm: alarm.with { $0.vibrates = false }, zone: zone)
                .padding(.top, 16)
        }
    }

    /// The built-in tones and Chimes, plus the alarm's own sound if it is
    /// another and not a custom tone (a sleep sound chosen before there
    /// were tones, or a deleted custom tone).
    private var choices: [Soundscape] {
        var list = snapshot.alarmSounds
        if let id = alarm.soundID, !list.contains(where: { $0.id == id }), !snapshot.customTones.contains(where: { $0.id == id }) {
            list.append(Soundscape(id: id, name: snapshot.soundName(id) ?? id.capitalized, symbol: "speaker.wave.2"))
        }
        return list
    }

    private func row(id: String?, title: String, showsLine: Bool) -> some View {
        Button {
            alarm.soundID = id
        } label: {
            Row(title: title, showsLine: showsLine) {
                if alarm.soundID == id {
                    Image(systemName: "checkmark")
                        .font(.body.weight(.semibold))
                        .foregroundStyle(Theme.cool)
                }
            }
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(alarm.soundID == id ? .isSelected : [])
        .sensoryFeedback(.selection, trigger: alarm.soundID)
    }
}

/// Whether the bed vibrates, its pattern and strength.
struct AlarmVibrationPage: View {
    let zone: Zone
    @Binding var alarm: Alarm

    var body: some View {
        Screen(title: "Vibration") {
            Panel {
                Toggle(isOn: $alarm.vibrates) {
                    Row(title: "Vibrate the bed", showsLine: false)
                }
                .tint(Theme.cool)
                if alarm.vibrates {
                    Dropdown(
                        title: "Vibration pattern",
                        selection: $alarm.vibrationPattern,
                        options: [VibrationPattern.rise, .double].map { ($0, $0.name) }
                    )
                    Dropdown(
                        title: "Strength",
                        selection: Binding(
                            get: { VibrationStrength(intensity: alarm.vibrationIntensity) },
                            set: { alarm.vibrationIntensity = $0.rawValue }
                        ),
                        options: VibrationStrength.allCases.map { ($0, $0.name) }
                    )
                }
            }
            .animation(.snappy(duration: 0.25), value: alarm.vibrates)
            // The vibration alone, without the sound.
            AlarmTryIt(alarm: alarm.with { $0.soundID = nil }, zone: zone)
                .padding(.top, 16)
        }
    }
}

/// Warming the bed before the alarm rings.
struct ThermalAlarmPage: View {
    let snapshot: HubSnapshot
    @Binding var alarm: Alarm
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale

    var body: some View {
        Screen(title: "Thermal alarm") {
            Panel {
                Toggle(isOn: Binding(get: { alarm.thermalWakeMinutes > 0 }, set: { alarm.thermalWakeMinutes = $0 ? 30 : 0 })) {
                    Row(title: "Warm the bed first", showsLine: false)
                }
                .tint(Theme.cool)
                if alarm.thermalWakeMinutes > 0 {
                    Row(title: "Warm to") {
                        HStack(spacing: 0) {
                            GlassKey(symbol: "minus", label: "Cooler", size: 44) {
                                alarm.thermalWakeLevel = unit.stepped(level: alarm.thermalWakeLevel, by: -1, limits: snapshot.limits)
                            }
                            Text(unit.formatted(level: alarm.thermalWakeLevel))
                                .font(.numeral(28))
                                .foregroundStyle(Theme.temperature(alarm.thermalWakeLevel))
                                .contentTransition(.numericText(value: Double(alarm.thermalWakeLevel)))
                                .animation(.snappy(duration: 0.25), value: alarm.thermalWakeLevel)
                                .frame(width: 64)
                            GlassKey(symbol: "plus", label: "Warmer", size: 44) {
                                alarm.thermalWakeLevel = unit.stepped(level: alarm.thermalWakeLevel, by: 1, limits: snapshot.limits)
                            }
                        }
                    }
                    .frame(minHeight: 72)
                    Dropdown(
                        title: "Starts",
                        selection: $alarm.thermalWakeMinutes,
                        options: startChoices.map { ($0, "\($0) min before") }
                    )
                }
            }
            .animation(.snappy(duration: 0.25), value: alarm.thermalWakeMinutes > 0)
        }
    }

    /// The usual lead times, plus the alarm's own if it is another.
    private var startChoices: [Int] {
        Set([15, 20, 30, 45, 60, alarm.thermalWakeMinutes]).filter { $0 > 0 }.sorted()
    }
}

extension Alarm {
    /// A copy with `change` made.
    func with(_ change: (inout Alarm) -> Void) -> Alarm {
        var copy = self
        change(&copy)
        return copy
    }
}

/// Rings the bed with `alarm` for a few seconds, saved or not.
struct AlarmTryIt: View {
    let alarm: Alarm
    let zone: Zone

    @State private var tryingUntil: Date?
    @State private var tryError: String?
    @Environment(BedStore.self) private var store

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            // The button stays outside the TimelineView so a tick never
            // rebuilds it mid-tap; only the label counts down.
            Button(action: preview) {
                TimelineView(.periodic(from: .now, by: 1)) { context in
                    let left = secondsLeft(at: context.date)
                    Text(left > 0 ? "Ringing · \(left) s" : "Try it")
                        .font(.headline)
                        .monospacedDigit()
                        .foregroundStyle(canTry ? Theme.ink : Theme.faint)
                }
                .frame(maxWidth: .infinity, minHeight: 56)
                // The whole bar takes the tap, not just the words.
                .contentShape(.rect)
            }
            .buttonStyle(KeyPressStyle())
            .glassEffect(.regular, in: .rect(cornerRadius: 12))
            .disabled(!canTry || tryingUntil != nil)
            .sensoryFeedback(.impact(weight: .light), trigger: tryingUntil) { _, new in new != nil }
            if let problem = store.controlProblem ?? tryError {
                Text(problem)
                    .font(.subheadline)
                    .foregroundStyle(Theme.warm)
                    .padding(.horizontal, 20)
            }
        }
        .task(id: tryingUntil) {
            // Re-enables the button when the preview ends.
            guard let tryingUntil else { return }
            try? await Task.sleep(until: .now + .seconds(max(0, tryingUntil.timeIntervalSinceNow)))
            if self.tryingUntil == tryingUntil { self.tryingUntil = nil }
        }
    }

    /// Off while there is nothing to ring (no sound, or vibration off).
    private var canTry: Bool {
        (alarm.vibrates || alarm.soundID != nil) && store.canControl
    }

    private func secondsLeft(at date: Date) -> Int {
        tryingUntil.map { max(0, Int($0.timeIntervalSince(date).rounded(.up))) } ?? 0
    }

    private func preview() {
        tryError = nil
        let until = Date.now.addingTimeInterval(Double(HubCommand.previewSeconds))
        tryingUntil = until
        let command = HubCommand.previewAlarm(alarm, zone: zone)
        Task {
            do {
                try await store.sendNow(command)
            } catch {
                if tryingUntil == until { tryingUntil = nil }
                tryError = "Didn't ring: \(error.localizedDescription)"
            }
        }
    }
}
