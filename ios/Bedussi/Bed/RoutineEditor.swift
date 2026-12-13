import BedussiKit
import SwiftUI

struct RoutineEditor: View {
    let snapshot: HubSnapshot
    @State private var profile: Profile

    @State private var routine: BedtimeRoutine
    @State private var date: Date
    @State private var confirmingDelete = false
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    init(snapshot: HubSnapshot, profile: Profile, routine: BedtimeRoutine) {
        self.snapshot = snapshot
        _profile = State(initialValue: profile)
        _routine = State(initialValue: routine)
        _date = State(initialValue: routine.bedtime.date(on: .now))
    }

    private var isNew: Bool {
        !profile.bedtimeRoutines.contains { $0.id == routine.id }
    }

    private var temperature: String {
        if let level = routine.bedtimeLevel { return unit.formatted(level: level) }
        return "Usual (\(unit.formatted(level: profile.night.bedtimeLevel)))"
    }

    var body: some View {
        NavigationStack {
            Screen {
                SchedulePicker(date: $date, weekdays: $routine.weekdays)
                let moves = profile.bedtimeRoutines.moves(for: routine)
                if routine.weekdays.isEmpty {
                    Text("Select at least one night.").font(.footnote).foregroundStyle(Theme.dim)
                } else if !moves.isEmpty {
                    Text(moves).font(.footnote).foregroundStyle(Theme.dim)
                }

                Panel {
                    Row(title: "Name", showsLine: false) {
                        TextField("Schedule name", text: $routine.name)
                            .multilineTextAlignment(.trailing)
                            .submitLabel(.done)
                    }
                    option(.temperature, value: temperature)
                    if !snapshot.presets.isEmpty && store.movesBaseBySchedule {
                        option(.elevation, value: snapshot.presetTitle(routine.basePresetID))
                    }
                    if !snapshot.soundscapes.isEmpty {
                        option(.audio, value: snapshot.audioTitle(routine.audio))
                    }
                }
                .buttonStyle(.plain)
                .padding(.top, 24)

                if !isNew {
                    Panel {
                        Button(role: .destructive) {
                            confirmingDelete = true
                        } label: {
                            Text("Delete schedule")
                                .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                                .contentShape(.rect)
                        }
                        .confirmationDialog("Delete this schedule?", isPresented: $confirmingDelete, titleVisibility: .visible) {
                            Button("Delete", role: .destructive) {
                                store.save(profile) { $0.bedtimeRoutines.removeAll { $0.id == routine.id } }
                                dismiss()
                            }
                        }
                    }
                    .padding(.top, 28)
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .navigationTitle(isNew ? "New schedule" : "Schedule")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", role: .cancel) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done", action: save)
                        .disabled(routine.weekdays.isEmpty)
                }
            }
        }
    }

    private func option(_ field: BedtimeSetting, value: String) -> some View {
        NavigationLink {
            Form {
                switch field {
                case .temperature: temperatureControls
                case .elevation:
                    Picker("Elevation", selection: $routine.basePresetID) {
                        Text(snapshot.presetTitle(nil)).tag(UUID?.none)
                        ForEach(snapshot.presets) { preset in
                            Text(preset.name).tag(Optional(preset.id))
                        }
                    }
                    .pickerStyle(.inline)
                    .labelsHidden()
                case .audio: audioControls
                }
            }
            .scrollContentBackground(.hidden)
            .background { Ground() }
            .navigationTitle(field.rawValue)
            .navigationBarTitleDisplayMode(.inline)
        } label: {
            Row(title: field.rawValue) { RowValue(value) }
        }
    }

    private var temperatureControls: some View {
        Section {
            Toggle("Use usual temperature (\(unit.formatted(level: profile.night.bedtimeLevel)))", isOn: Binding(
                get: { routine.bedtimeLevel == nil },
                set: { routine.bedtimeLevel = $0 ? nil : profile.night.bedtimeLevel }
            ))
            if let level = routine.bedtimeLevel {
                Stepper {
                    Text(temperature).font(.numeral(28)).foregroundStyle(Theme.temperature(level))
                } onIncrement: {
                    stepTemperature(1)
                } onDecrement: {
                    stepTemperature(-1)
                }
            }
        } footer: {
            Text("This setting applies at bedtime. Night and Dawn use your usual temperatures.")
        }
    }

    private func stepTemperature(_ steps: Int) {
        guard let level = routine.bedtimeLevel else { return }
        routine.bedtimeLevel = unit.stepped(level: level, by: steps, limits: snapshot.limits)
    }

    private var audioControls: some View {
        Section {
            Picker("Sound", selection: Binding(
                get: { routine.audio?.soundID },
                set: { id in
                    routine.audio = id.map { BedtimeRoutine.Audio(soundID: $0, minutes: routine.audio?.minutes ?? 30) }
                }
            )) {
                Text("Off").tag(String?.none)
                ForEach(snapshot.soundscapes) { sound in
                    Text(sound.name).tag(Optional(sound.id))
                }
            }
            if let audio = routine.audio {
                Picker("Stop after", selection: Binding(
                    get: { audio.minutes },
                    set: { routine.audio?.minutes = $0 }
                )) {
                    ForEach([15, 30, 45, 60, 120, 0], id: \.self) { minutes in
                        Text(Countdown.stopAfterText(minutes)).tag(minutes)
                    }
                }
            }
        }
    }

    private func save() {
        var saved = routine
        saved.bedtime = TimeOfDay(date: date)
        saved.name = saved.name.trimmingCharacters(in: .whitespacesAndNewlines)
        store.save(profile) { $0.bedtimeRoutines.apply(saved) }
        dismiss()
    }
}
