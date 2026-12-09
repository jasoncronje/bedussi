import BedussiKit
import SwiftUI

/// One night: when the side turns on, the temperature changes on the way, and when it turns off.
struct DayScheduleEditorView: View {
    let side: Side
    let weekday: Weekday
    let limits: TemperatureLimits

    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var draft: DaySchedule

    init(side: Side, weekday: Weekday, schedule: DaySchedule, limits: TemperatureLimits) {
        self.side = side
        self.weekday = weekday
        self.limits = limits
        _draft = State(initialValue: schedule)
    }

    var body: some View {
        Form {
            Section {
                Toggle("Run this night", isOn: $draft.isEnabled)
            }

            if draft.isEnabled {
                Section {
                    NightLevelChart(schedule: draft)
                        .frame(height: 120)
                        .listRowInsets(EdgeInsets(top: 12, leading: 12, bottom: 12, trailing: 12))
                }

                Section("Bedtime") {
                    DatePicker("Turn on", selection: $draft.bedtime.asDate, displayedComponents: .hourAndMinute)
                    LevelStepper(title: "Temperature", level: $draft.bedtimeLevel, limits: limits)
                }

                Section {
                    ForEach($draft.phases) { $phase in
                        DatePicker("Change at", selection: $phase.start.asDate, displayedComponents: .hourAndMinute)
                        LevelStepper(title: "Temperature", level: $phase.level, limits: limits)
                            .listRowSeparator(.visible, edges: .bottom)
                            .swipeActions {
                                Button("Delete", systemImage: "trash", role: .destructive) {
                                    draft.phases.removeAll { $0.id == phase.id }
                                }
                            }
                    }
                    Button("Add Change", systemImage: "plus", action: addPhase)
                } header: {
                    Text("During the night")
                } footer: {
                    Text("Swipe a temperature row to remove its change.")
                }

                Section("Morning") {
                    DatePicker("Turn off", selection: $draft.wake.asDate, displayedComponents: .hourAndMinute)
                }
            }

            Section {
                Button("Use for Every Night", systemImage: "square.on.square", action: saveForEveryNight)
            }
        }
        .navigationTitle(weekday.name())
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button("Save") {
                    store.send(.setDaySchedule(side, weekday, draft))
                    dismiss()
                }
            }
        }
    }

    /// Adds a change halfway between the last one and the morning.
    private func addPhase() {
        let last = draft.orderedPhases.last?.start ?? draft.bedtime
        let remaining = draft.wake.minutes(after: last)
        let start = TimeOfDay(minutes: last.minutes + max(remaining / 2 / 15 * 15, 15))
        draft.phases.append(SchedulePhase(start: start, level: draft.orderedPhases.last?.level ?? draft.bedtimeLevel))
    }

    private func saveForEveryNight() {
        for day in Weekday.allCases {
            var copy = draft
            copy.phases = draft.phases.map { SchedulePhase(start: $0.start, level: $0.level) }
            store.send(.setDaySchedule(side, day, day == weekday ? draft : copy))
        }
        dismiss()
    }
}
