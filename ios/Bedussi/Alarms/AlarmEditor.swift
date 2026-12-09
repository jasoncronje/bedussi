import BedussiKit
import SwiftUI

/// Everything one alarm does.
struct AlarmEditor: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var alarm: Alarm
    @State private var date: Date
    @State private var isConfirmingDelete = false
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
                Toggle(isOn: Binding(get: { alarm.thermalWakeMinutes > 0 }, set: { alarm.thermalWakeMinutes = $0 ? 30 : 0 })) {
                    Row(title: "Warm the bed first", showsLine: false)
                }
                .tint(Theme.cool)
                if alarm.thermalWakeMinutes > 0 {
                    Row(title: "Warm to") {
                        HStack(spacing: 0) {
                            GlassKey(symbol: "minus", label: "Cooler", size: 44, repeats: true) {
                                alarm.thermalWakeLevel = unit.stepped(level: alarm.thermalWakeLevel, by: -1, limits: snapshot.limits)
                            }
                            Text(unit.formatted(level: alarm.thermalWakeLevel))
                                .font(.numeral(28))
                                .foregroundStyle(Theme.temperature(alarm.thermalWakeLevel))
                                .contentTransition(.numericText(value: Double(alarm.thermalWakeLevel)))
                                .animation(.snappy(duration: 0.25), value: alarm.thermalWakeLevel)
                                .frame(width: 64)
                            GlassKey(symbol: "plus", label: "Warmer", size: 44, repeats: true) {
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
                Toggle(isOn: $alarm.vibrates) {
                    Row(title: "Vibration")
                }
                .tint(Theme.cool)
                Menu {
                    Picker("Sound", selection: $alarm.soundID) {
                        Text("None").tag(String?.none)
                        ForEach(snapshot.soundscapes) { sound in
                            Text(sound.name).tag(String?.some(sound.id))
                        }
                    }
                } label: {
                    Row(title: "Sound") {
                        RowValue(snapshot.soundscapes.first { $0.id == alarm.soundID }?.name ?? "None")
                    }
                }
                .buttonStyle(.plain)
                }
                if !isNew {
                    Panel {
                    Button {
                        store.send(.previewAlarm(profileID: profile.id, id: alarm.id))
                        dismiss()
                    } label: {
                        Row(title: "Try it", showsLine: false)
                    }
                    .buttonStyle(.plain)
                    Button(role: .destructive) {
                        isConfirmingDelete = true
                    } label: {
                        Text("Delete alarm")
                            .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                            .contentShape(.rect)
                            .overlay(alignment: .top) { Hairline() }
                    }
                    .confirmationDialog("Delete this alarm?", isPresented: $isConfirmingDelete, titleVisibility: .visible) {
                        Button("Delete", role: .destructive) {
                            store.save(profile) { $0.alarms.removeAll { $0.id == alarm.id } }
                            dismiss()
                        }
                    }
                    }
                    .padding(.top, 12)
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
