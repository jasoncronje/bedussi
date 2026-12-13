import BedussiKit
import SwiftUI

/// Everything one alarm does.
struct AlarmEditor: View {
    let snapshot: HubSnapshot
    @State private var profile: Profile

    @State private var alarm: Alarm
    @State private var date: Date
    @State private var isConfirmingDelete = false
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    init(snapshot: HubSnapshot, profile: Profile, alarm: Alarm) {
        self.snapshot = snapshot
        _profile = State(initialValue: profile)
        _alarm = State(initialValue: alarm)
        _date = State(initialValue: alarm.time.date(on: .now))
    }

    private var isNew: Bool {
        !profile.alarms.contains { $0.id == alarm.id }
    }

    var body: some View {
        NavigationStack {
            Screen {
                SchedulePicker(date: $date, weekdays: $alarm.weekdays)
                    .padding(.bottom, 24)

                Panel {
                    NavigationLink {
                        AlarmSoundPage(snapshot: snapshot, zone: profile.zone, alarm: $alarm)
                    } label: {
                        Row(title: "Sound", showsLine: false) { RowValue(soundSummary) }
                    }
                    NavigationLink {
                        AlarmVibrationPage(zone: profile.zone, alarm: $alarm)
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

                if let warning = alarm.bedOutputWarning(in: snapshot, for: profile, isDemo: store.isDemo) {
                    Text(warning)
                        .font(.subheadline)
                        .foregroundStyle(Theme.warm)
                        .padding(.top, 8)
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

    private var soundSummary: String {
        guard let id = alarm.soundID else { return "None" }
        let name = snapshot.soundName(id) ?? id.capitalized
        return "\(name) · \(alarm.soundVolume ?? snapshot.speaker.volume)%"
    }

    private var vibrationSummary: String {
        guard alarm.vibrates else { return "Off" }
        return "\(alarm.vibrationPattern.name) · \(VibrationStrength(intensity: alarm.vibrationIntensity).name)"
    }

    private var thermalSummary: String {
        guard alarm.thermalWakeMinutes > 0 else { return "Off" }
        return "\(unit.formatted(level: alarm.thermalWakeLevel)) · \(alarm.thermalWakeMinutes) min"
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
