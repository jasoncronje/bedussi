import BedussiKit
import SwiftUI

struct AlarmEditorView: View {
    let side: Side
    let isNew: Bool
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var draft: Alarm

    init(alarm: Alarm, side: Side, isNew: Bool, snapshot: HubSnapshot) {
        self.side = side
        self.isNew = isNew
        self.snapshot = snapshot
        _draft = State(initialValue: alarm)
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    DatePicker("Time", selection: $draft.time.asDate, displayedComponents: .hourAndMinute)
                        .datePickerStyle(.wheel)
                        .labelsHidden()
                        .frame(maxWidth: .infinity)
                    WeekdayPicker(selection: $draft.weekdays)
                } footer: {
                    Text(draft.daysDescription)
                }

                Section("Vibration") {
                    Toggle("Vibrate", isOn: $draft.vibrates)
                    if draft.vibrates {
                        Slider(value: $draft.vibrationIntensityValue, in: 1...100) {
                            Text("Strength")
                        } minimumValueLabel: {
                            Image(systemName: "waveform.path").imageScale(.small)
                        } maximumValueLabel: {
                            Image(systemName: "waveform.path").imageScale(.large)
                        }
                        Picker("Pattern", selection: $draft.vibrationPattern) {
                            Text("Rising").tag(VibrationPattern.rise)
                            Text("Double pulse").tag(VibrationPattern.double)
                        }
                    }
                }

                Section {
                    Picker("Start warming", selection: $draft.thermalWakeMinutes) {
                        Text("Off").tag(0)
                        ForEach([10, 20, 30, 45], id: \.self) { minutes in
                            Text("\(minutes) min before").tag(minutes)
                        }
                    }
                    if draft.thermalWakeMinutes > 0 {
                        LevelStepper(title: "Warm to", level: $draft.thermalWakeLevel, limits: snapshot.limits)
                    }
                } header: {
                    Text("Thermal wake")
                } footer: {
                    Text("The bed warms gradually before the alarm.")
                }

                Section("Sound") {
                    Picker("Speaker", selection: $draft.soundID) {
                        Text("None").tag(String?.none)
                        ForEach(snapshot.soundscapes) { sound in
                            Text(sound.name).tag(String?.some(sound.id))
                        }
                    }
                }

                if !isNew {
                    Section {
                        Button("Preview Alarm", systemImage: "play.fill") {
                            store.send(.saveAlarm(side, draft))
                            store.send(.previewAlarm(side, id: draft.id))
                            dismiss()
                        }
                        Button("Delete Alarm", systemImage: "trash", role: .destructive) {
                            store.send(.deleteAlarm(side, id: draft.id))
                            dismiss()
                        }
                    }
                }
            }
            .navigationTitle(isNew ? "New Alarm" : "Edit Alarm")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", role: .cancel) {
                        dismiss()
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        store.send(.saveAlarm(side, draft))
                        dismiss()
                    }
                }
            }
        }
    }
}
