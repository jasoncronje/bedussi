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

                Panel {
                    NavigationLink {
                        AlarmSoundPage(snapshot: snapshot, alarm: $alarm)
                    } label: {
                        Row(title: "Sound", showsLine: false) { RowValue(soundSummary) }
                    }
                    NavigationLink {
                        AlarmVibrationPage(alarm: $alarm)
                    } label: {
                        Row(title: "Vibration") { RowValue(vibrationSummary) }
                    }
                    NavigationLink {
                        ThermalAlarmPage(snapshot: snapshot, alarm: $alarm)
                    } label: {
                        Row(title: "Thermal alarm") { RowValue(thermalSummary) }
                    }
                }
                .buttonStyle(.plain)
                tryIt
                    .padding(.top, 12)
                    .padding(.bottom, 12)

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

    private var soundSummary: String {
        guard let id = alarm.soundID else { return "None" }
        let name = snapshot.soundName(id) ?? id.capitalized
        return "\(name) · \(alarm.soundVolume(speaker: snapshot.speaker.volume))%"
    }

    private var vibrationSummary: String {
        guard alarm.vibrates else { return "Off" }
        return "\(alarm.vibrationPattern.name) · \(VibrationStrength(intensity: alarm.vibrationIntensity).name)"
    }

    private var thermalSummary: String {
        guard alarm.thermalWakeMinutes > 0 else { return "Off" }
        return "\(unit.formatted(level: alarm.thermalWakeLevel)) · \(alarm.thermalWakeMinutes) min"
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
            if let tryItProblem {
                Text(tryItProblem)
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
