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
        }
    }

    /// The alarm tones and Chimes, plus the alarm's own sound if it is
    /// another (a sleep sound chosen before there were tones).
    private var choices: [Soundscape] {
        var list = snapshot.alarmSounds
        if let id = alarm.soundID, !list.contains(where: { $0.id == id }) {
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
