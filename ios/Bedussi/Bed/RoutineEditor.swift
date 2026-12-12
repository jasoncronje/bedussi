import BedussiKit
import SwiftUI

struct RoutineEditor: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State var routine: BedtimeRoutine
    @State private var setting: BedtimeSetting?
    @State private var pickingTime = false
    @State private var confirmingDelete = false
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    private var isNew: Bool {
        !profile.bedtimeRoutines.contains { $0.id == routine.id }
    }

    private var temperature: String {
        if let level = routine.bedtimeLevel { return unit.formatted(level: level) }
        return "Usual (\(unit.formatted(level: profile.night.bedtimeLevel)))"
    }

    var body: some View {
        NavigationStack {
            Screen(isClear: true) {
                HStack {
                    Text("Name").foregroundStyle(.secondary)
                    TextField("Routine name", text: $routine.name)
                        .multilineTextAlignment(.trailing)
                        .fontWeight(.semibold)
                        .submitLabel(.done)
                }
                .frame(minHeight: 62)
                .bedtimePanel()

                Button { pickingTime = true } label: {
                    HStack {
                        BedtimeClock(time: routine.bedtime)
                        Image(systemName: "chevron.down").foregroundStyle(.secondary)
                    }
                    .padding(.vertical, 22)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityHint("Change bedtime")

                VStack(alignment: .leading, spacing: 8) {
                    Text("Repeat").foregroundStyle(.secondary)
                    BedtimeDays(selection: routine.weekdays, multiple: true) { day in
                        if routine.weekdays.contains(day) {
                            routine.weekdays.remove(day)
                        } else {
                            routine.weekdays.insert(day)
                        }
                    }
                    let moves = profile.bedtimeRoutines.moves(for: routine)
                    if routine.weekdays.isEmpty {
                        Text("Select at least one night.").font(.footnote).foregroundStyle(.secondary)
                    } else if !moves.isEmpty {
                        Text(moves).font(.footnote).foregroundStyle(.orange)
                    }
                }

                Text("At bedtime")
                    .font(.title3.bold())
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 28)
                    .padding(.bottom, 12)
                VStack(spacing: 0) {
                    option(.temperature, value: temperature)
                    if !snapshot.presets.isEmpty && store.movesBaseBySchedule {
                        Divider()
                        option(.elevation, value: snapshot.presetTitle(routine.basePresetID))
                    }
                    if !snapshot.soundscapes.isEmpty {
                        Divider()
                        option(.audio, value: snapshot.audioTitle(routine.audio))
                    }
                }
                .bedtimePanel()

                if !isNew {
                    Button("Delete routine", role: .destructive) { confirmingDelete = true }
                        .padding(.top, 28)
                        .confirmationDialog("Delete this routine?", isPresented: $confirmingDelete, titleVisibility: .visible) {
                            Button("Delete", role: .destructive) {
                                store.save(profile) { $0.bedtimeRoutines.removeAll { $0.id == routine.id } }
                                dismiss()
                            }
                        }
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .background(LinearGradient(colors: [Color(red: 0.11, green: 0.14, blue: 0.22), BedtimeStyle.ground],
                                       startPoint: .top, endPoint: .center).ignoresSafeArea())
            .navigationTitle(isNew ? "New routine" : "Edit routine")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", systemImage: "xmark", role: .cancel) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save", systemImage: "checkmark", action: save)
                        .disabled(routine.weekdays.isEmpty)
                        .tint(BedtimeStyle.accent)
                }
            }
        }
        .preferredColorScheme(.dark)
        .sheet(isPresented: $pickingTime) {
            TimeSheet(title: "Bedtime", time: routine.bedtime) { routine.bedtime = $0 }
        }
        .sheet(item: $setting) { field in
            NavigationStack {
                Form {
                    switch field {
                    case .temperature: temperatureControls
                    case .elevation:
                        Picker("Elevation", selection: $routine.basePresetID) {
                            Text("No move").tag(UUID?.none)
                            ForEach(snapshot.presets) { preset in
                                Text(preset.name).tag(Optional(preset.id))
                            }
                        }
                        .pickerStyle(.inline)
                        .labelsHidden()
                    case .audio: audioControls
                    }
                }
                .navigationTitle(field.rawValue)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Done") { setting = nil }
                    }
                }
            }
            .presentationDetents([.medium, .large])
        }
    }

    private func option(_ field: BedtimeSetting, value: String) -> some View {
        Button { setting = field } label: {
            HStack(spacing: 10) {
                field.icon.frame(width: 24)
                Text(field.rawValue)
                Spacer(minLength: 0)
                RowValue(value).foregroundStyle(.secondary).multilineTextAlignment(.trailing)
            }
            .frame(minHeight: 64)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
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
        saved.name = saved.name.trimmingCharacters(in: .whitespacesAndNewlines)
        store.save(profile) { $0.bedtimeRoutines.apply(saved) }
        dismiss()
    }
}
