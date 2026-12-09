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
            volume
            Panel {
                row(id: nil, title: "None", showsLine: false)
                ForEach(choices, id: \.id) { sound in
                    row(id: sound.id, title: sound.name, showsLine: true)
                }
                if snapshot.alarmSounds.isEmpty {
                    Row(title: "No speaker", subtitle: "Sounds show here when the Base speaker is connected.")
                }
            }
            .padding(.top, 16)
            if !snapshot.alarmSounds.isEmpty {
                SectionLabel("Your tones")
                CustomTonesPanel(tones: snapshot.customTones, fallbackID: snapshot.alarmSounds.first?.id, soundID: $alarm.soundID)
            }
        }
        // The sound alone, without the vibration.
        .alarmPreview(alarm.with { $0.vibrates = false }, zone: zone)
    }

    /// The alarm's own volume. Dimmed, not hidden, with no sound, so the
    /// list below doesn't jump.
    private var volume: some View {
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
        .disabled(alarm.soundID == nil)
        .opacity(alarm.soundID == nil ? 0.5 : 1)
    }

    /// The built-in tones and Chimes, plus the alarm's own sound if it is
    /// another and not a custom tone (a sleep sound chosen before there
    /// were tones, or a deleted custom tone).
    private var choices: [Soundscape] {
        var list = snapshot.alarmSounds
        // A custom tone shows under Your tones, even one just added that
        // the hub's next state doesn't list yet.
        if let id = alarm.soundID, !list.contains(where: { $0.id == id }), !id.hasPrefix("custom-") {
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
        }
        // The vibration alone, without the sound.
        .alarmPreview(alarm.with { $0.soundID = nil }, zone: zone)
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

extension View {
    /// A play/pause button at the top right that rings the bed with `alarm`
    /// (saved or not) until it is paused or the screen goes away.
    func alarmPreview(_ alarm: Alarm, zone: Zone) -> some View {
        modifier(AlarmPreview(alarm: alarm, zone: zone))
    }
}

private struct AlarmPreview: ViewModifier {
    let alarm: Alarm
    let zone: Zone

    @State private var isPlaying = false
    /// Whether the hub may be playing a preview this screen asked for.
    @State private var sent = false
    @State private var problem: String?
    @Environment(BedStore.self) private var store
    @Environment(\.scenePhase) private var scenePhase

    func body(content: Content) -> some View {
        content
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button(isPlaying ? "Pause" : "Play", systemImage: isPlaying ? "pause.fill" : "play.fill") {
                        problem = nil
                        isPlaying.toggle()
                    }
                    .contentTransition(.symbolEffect(.replace))
                    .disabled(!canPlay && !isPlaying)
                    .sensoryFeedback(.impact(weight: .light), trigger: isPlaying)
                }
            }
            .safeAreaInset(edge: .bottom) {
                if let problem {
                    Text(problem)
                        .font(.subheadline)
                        .foregroundStyle(Theme.warm)
                        .padding(.horizontal, 20)
                        .padding(.vertical, 12)
                        .glassEffect(.regular, in: .capsule)
                        .padding(.bottom, 8)
                }
            }
            // Plays, plays again before the hub's time runs out, and plays
            // the new settings when they change.
            .task(id: isPlaying ? alarm : nil) {
                guard isPlaying else {
                    stop()
                    return
                }
                if sent {
                    // A slider drag sends once it settles.
                    try? await Task.sleep(for: .milliseconds(300))
                }
                while !Task.isCancelled {
                    do {
                        try await store.sendNow(.previewAlarm(alarm, zone: zone))
                        sent = true
                    } catch is CancellationError {
                        return
                    } catch {
                        problem = "Didn't play: \(error.localizedDescription)"
                        isPlaying = false
                        return
                    }
                    try? await Task.sleep(for: .seconds(HubCommand.previewSeconds - 15))
                }
            }
            .onChange(of: canPlay) { _, can in
                if !can { isPlaying = false }
            }
            .onChange(of: scenePhase) { _, phase in
                if phase != .active { isPlaying = false }
            }
            .onDisappear {
                isPlaying = false
                stop()
            }
    }

    /// Off while there is nothing to ring (no sound, or vibration off).
    private var canPlay: Bool {
        (alarm.vibrates || alarm.soundID != nil) && store.canControl
    }

    private func stop() {
        guard sent else { return }
        sent = false
        Task { try? await store.sendNow(.stopPreview) }
    }
}
