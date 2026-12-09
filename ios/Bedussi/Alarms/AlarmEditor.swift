import BedussiKit
import SwiftUI

/// Everything one alarm does.
struct AlarmEditor: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var alarm: Alarm
    @State private var date: Date
    @State private var isConfirmingDelete = false
    @State private var tryingUntil: Date?
    @State private var tryError: String?
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    init(snapshot: HubSnapshot, profile: Profile, alarm: Alarm) {
        self.snapshot = snapshot
        self.profile = profile
        _alarm = State(initialValue: alarm)
        _date = State(initialValue: alarm.time.date(on: .now))
    }

    private var isNew: Bool {
        !profile.alarms.contains { $0.id == alarm.id }
    }

    var body: some View {
        NavigationStack {
            Screen {
                DatePicker("Time", selection: $date, displayedComponents: .hourAndMinute)
                    .datePickerStyle(.wheel)
                    .labelsHidden()

                WeekdayRow(weekdays: $alarm.weekdays)
                    .padding(.top, 8)
                    .padding(.bottom, 24)

                SectionLabel("Sound")
                soundPanel
                SectionLabel("Vibration")
                vibrationPanel
                tryIt
                    .padding(.top, 12)

                SectionLabel("Before it rings")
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
                    Menu {
                        Picker("Starts", selection: $alarm.thermalWakeMinutes) {
                            ForEach([15, 30, 45, 60], id: \.self) { minutes in
                                Text("\(minutes) min before").tag(minutes)
                            }
                        }
                    } label: {
                        Row(title: "Starts") {
                            RowValue("\(alarm.thermalWakeMinutes) min before")
                        }
                    }
                    .buttonStyle(.plain)
                }
                }
                if !isNew {
                    Panel {
                    Button(role: .destructive) {
                        isConfirmingDelete = true
                    } label: {
                        Text("Delete alarm")
                            .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                            .contentShape(.rect)
                    }
                    .confirmationDialog("Delete this alarm?", isPresented: $isConfirmingDelete, titleVisibility: .visible) {
                        Button("Delete", role: .destructive) {
                            store.save(profile) { $0.alarms.removeAll { $0.id == alarm.id } }
                            dismiss()
                        }
                    }
                    }
                    .padding(.top, 28)
                }
            }
            .navigationTitle(isNew ? "New alarm" : "Alarm")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", role: .cancel) {
                        dismiss()
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done", action: save)
                }
            }
        }
    }

    /// The hub's alarm sounds, in the open: the first choice is no sound.
    private var soundPanel: some View {
        Panel {
            soundRow(id: nil, title: "None", subtitle: alarm.vibrates ? "Vibration only" : nil, showsLine: false)
            ForEach(soundChoices, id: \.id) { sound in
                soundRow(id: sound.id, title: sound.name, subtitle: nil, showsLine: true)
            }
            if snapshot.alarmSounds.isEmpty {
                Row(title: "No speaker", subtitle: "Sounds show here when the Base speaker is connected.")
            }
            if alarm.soundID != nil {
                Hairline()
                HStack {
                    Text("Volume")
                        .foregroundStyle(Theme.ink)
                    Spacer()
                    Text("\(soundVolume)%")
                        .font(.numeral(20))
                        .foregroundStyle(Theme.dim)
                        .contentTransition(.numericText(value: Double(soundVolume)))
                }
                .padding(.top, 16)
                Slider(
                    value: Binding(get: { Double(soundVolume) }, set: { alarm.soundVolume = Int($0) }),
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
                Text("Its own volume: sleep sounds keep theirs.")
                    .font(.subheadline)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.bottom, 12)
            }
        }
    }

    /// The alarm's volume, or the speaker's (rounded to the slider's steps)
    /// until it has its own.
    private var soundVolume: Int {
        alarm.soundVolume ?? min(100, max(10, Int((Double(snapshot.speaker.volume) / 10).rounded()) * 10))
    }

    /// The alarm tones and Chimes, plus the alarm's own sound if it is
    /// another (a sleep sound chosen before there were tones).
    private var soundChoices: [Soundscape] {
        var list = snapshot.alarmSounds
        if let id = alarm.soundID, !list.contains(where: { $0.id == id }) {
            list.append(Soundscape(id: id, name: snapshot.soundName(id) ?? id.capitalized, symbol: "speaker.wave.2"))
        }
        return list
    }

    private func soundRow(id: String?, title: String, subtitle: String?, showsLine: Bool) -> some View {
        Button {
            alarm.soundID = id
        } label: {
            Row(title: title, subtitle: subtitle, showsLine: showsLine) {
                if alarm.soundID == id {
                    Image(systemName: "checkmark")
                        .font(.body.weight(.semibold))
                        .foregroundStyle(Theme.cool)
                }
            }
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(alarm.soundID == id ? .isSelected : [])
    }

    private var vibrationPanel: some View {
        Panel {
            Toggle(isOn: $alarm.vibrates) {
                Row(title: "Vibrate the bed", showsLine: false)
            }
            .tint(Theme.cool)
            if alarm.vibrates {
                Hairline()
                Picker("Pattern", selection: $alarm.vibrationPattern) {
                    Text("Rise").tag(VibrationPattern.rise)
                    Text("Double").tag(VibrationPattern.double)
                }
                .pickerStyle(.segmented)
                .padding(.vertical, 12)
                Text(alarm.vibrationPattern == .rise ? "Starts soft and builds." : "Two firm pulses, again and again.")
                    .font(.subheadline)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.bottom, 12)
                Hairline()
                HStack {
                    Text("Strength")
                        .foregroundStyle(Theme.ink)
                    Spacer()
                    Text("\(alarm.vibrationIntensity)%")
                        .font(.numeral(20))
                        .foregroundStyle(Theme.dim)
                        .contentTransition(.numericText(value: Double(alarm.vibrationIntensity)))
                }
                .padding(.top, 16)
                Slider(
                    value: Binding(get: { Double(alarm.vibrationIntensity) }, set: { alarm.vibrationIntensity = Int($0) }),
                    in: 10...100,
                    step: 10
                ) {
                    Text("Strength")
                } minimumValueLabel: {
                    Text("Gentle").font(.caption).foregroundStyle(Theme.dim)
                } maximumValueLabel: {
                    Text("Strong").font(.caption).foregroundStyle(Theme.dim)
                }
                .tint(Theme.cool)
                .padding(.bottom, 12)
            }
        }
    }

    private var rings: Bool {
        alarm.vibrates || alarm.soundID != nil
    }

    /// Rings the bed with these settings for a few seconds, saved or not.
    private var tryIt: some View {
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
            .disabled(!canTry || isTrying)
            .sensoryFeedback(.impact(weight: .light), trigger: tryingUntil) { _, new in new != nil }
            Text(tryItNote)
                .font(.subheadline)
                .foregroundStyle(tryItProblem == nil ? Theme.dim : Theme.warm)
                .padding(.horizontal, 20)
        }
        .task(id: tryingUntil) {
            // Re-enables the button when the preview ends.
            guard let tryingUntil else { return }
            try? await Task.sleep(until: .now + .seconds(max(0, tryingUntil.timeIntervalSinceNow)))
            if self.tryingUntil == tryingUntil { self.tryingUntil = nil }
        }
    }

    private var isTrying: Bool { tryingUntil != nil }

    private var canTry: Bool { rings && store.canControl }

    private func secondsLeft(at date: Date) -> Int {
        tryingUntil.map { max(0, Int($0.timeIntervalSince(date).rounded(.up))) } ?? 0
    }

    /// Why Try it can't ring, or nil.
    private var tryItProblem: String? {
        if !rings { return "This alarm won't ring: pick a sound or turn on vibration." }
        return store.controlProblem ?? tryError
    }

    private var tryItNote: String {
        tryItProblem ?? "Rings \(profile.zone.phrase) for \(HubCommand.previewSeconds) seconds with these settings."
    }

    private func preview() {
        tryError = nil
        let until = Date.now.addingTimeInterval(Double(HubCommand.previewSeconds))
        tryingUntil = until
        let command = HubCommand.previewAlarm(alarm, zone: profile.zone)
        Task {
            do {
                try await store.sendNow(command)
            } catch {
                if tryingUntil == until { tryingUntil = nil }
                tryError = "Didn't ring: \(error.localizedDescription)"
            }
        }
    }

    private func save() {
        alarm.time = TimeOfDay(date: date)
        store.save(profile) { profile in
            if let index = profile.alarms.firstIndex(where: { $0.id == alarm.id }) {
                profile.alarms[index] = alarm
            } else {
                profile.alarms.append(alarm)
            }
        }
        dismiss()
    }
}
