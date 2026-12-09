import BedussiKit
import SwiftUI

/// Everything one alarm does.
struct AlarmEditor: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var alarm: Alarm
    @State private var date: Date
    @State private var isPickingTime = false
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
        Screen {
            ScreenHeader(title: "Alarm", leading: "Cancel", trailing: "Done") {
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
            .padding(.top, 8)

            Button {
                isPickingTime.toggle()
            } label: {
                Text(TimeOfDay(date: date).text)
                    .font(.system(size: 88, weight: .ultraLight))
                    .monospacedDigit()
                    .tracking(-3)
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .foregroundStyle(Theme.ink)
            }
            .buttonStyle(.plain)
            .accessibilityHint("Changes the time")
            .padding(.top, 24)
            if isPickingTime || isNew {
                DatePicker("Time", selection: $date, displayedComponents: .hourAndMinute)
                    .datePickerStyle(.wheel)
                    .labelsHidden()
            }

            WeekdayRow(weekdays: $alarm.weekdays)
                .padding(.top, 20)
                .padding(.bottom, 22)

            Toggle(isOn: Binding(get: { alarm.thermalWakeMinutes > 0 }, set: { alarm.thermalWakeMinutes = $0 ? 30 : 0 })) {
                Row(title: "Warm the bed first", subtitle: alarm.thermalWakeMinutes > 0 ? "For \(alarm.thermalWakeMinutes) min before, to \(unit.formatted(level: alarm.thermalWakeLevel))" : "Off")
            }
            .overlay(alignment: .top) { Hairline() }
            if alarm.thermalWakeMinutes > 0 {
                Row(title: "Wake temperature") {
                    HStack(spacing: 0) {
                        Button {
                            alarm.thermalWakeLevel = unit.stepped(level: alarm.thermalWakeLevel, by: -1, limits: snapshot.limits)
                        } label: {
                            Image(systemName: "minus")
                        }
                        .accessibilityLabel("Cooler")
                        Text(unit.formatted(level: alarm.thermalWakeLevel))
                            .font(.title2.weight(.light))
                            .monospacedDigit()
                            .foregroundStyle(Theme.warm)
                            .frame(width: 64)
                        Button {
                            alarm.thermalWakeLevel = unit.stepped(level: alarm.thermalWakeLevel, by: 1, limits: snapshot.limits)
                        } label: {
                            Image(systemName: "plus")
                        }
                        .accessibilityLabel("Warmer")
                    }
                    .buttonStyle(KeyButtonStyle(height: 44))
                    .frame(width: 152)
                }
            }
            Toggle(isOn: $alarm.vibrates) {
                Row(title: "Vibration", subtitle: "Gradual")
            }
            .overlay(alignment: .top) { Hairline() }
            Menu {
                Button("None") {
                    alarm.soundID = nil
                }
                ForEach(snapshot.soundscapes) { sound in
                    Button(sound.name) {
                        alarm.soundID = sound.id
                    }
                }
            } label: {
                Row(title: "Sound") {
                    RowValue(snapshot.soundscapes.first { $0.id == alarm.soundID }?.name ?? "None")
                }
            }
            .buttonStyle(.plain)
            if !isNew {
                Button {
                    store.save(profile) { $0.alarms.removeAll { $0.id == alarm.id } }
                    dismiss()
                } label: {
                    Row(title: "Delete alarm")
                }
                .buttonStyle(.plain)
            }
        }
        .toggleStyle(.flat)
        .presentationBackground(Theme.background)
    }
}
