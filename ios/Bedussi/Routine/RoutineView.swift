import BedussiKit
import SwiftUI

/// Alarms and the weekly temperature schedule for one profile.
struct RoutineView: View {
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store
    @State private var selectedSide = Side.left
    @State private var editingAlarm: Alarm?

    private var side: Side {
        snapshot.resolved(selectedSide)
    }

    private var profile: Profile {
        snapshot[profile: side]
    }

    var body: some View {
        NavigationStack {
            List {
                if snapshot.profileSides.count > 1 {
                    ProfilePicker(snapshot: snapshot, selection: $selectedSide)
                        .listRowBackground(Color.clear)
                        .listRowInsets(EdgeInsets())
                }

                Section("Alarms") {
                    ForEach(profile.alarms) { alarm in
                        AlarmRow(alarm: alarm, side: side) {
                            editingAlarm = alarm
                        }
                    }
                    .onDelete(perform: deleteAlarms)

                    Button("Add Alarm", systemImage: "plus") {
                        editingAlarm = Alarm()
                    }
                }

                Section {
                    ForEach(Weekday.ordered()) { day in
                        NavigationLink(value: day) {
                            DayScheduleRow(day: day, schedule: profile.schedule[day])
                        }
                    }
                } header: {
                    Text("Temperature schedule")
                } footer: {
                    Text("Each night belongs to the day it starts on.")
                }
            }
            .navigationTitle("Routine")
            .navigationDestination(for: Weekday.self) { day in
                DayScheduleEditorView(side: side, weekday: day, schedule: profile.schedule[day], limits: snapshot.limits)
            }
            .sheet(item: $editingAlarm) { alarm in
                AlarmEditorView(
                    alarm: alarm,
                    side: side,
                    isNew: !profile.alarms.contains { $0.id == alarm.id },
                    snapshot: snapshot
                )
            }
        }
    }

    private func deleteAlarms(at offsets: IndexSet) {
        for index in offsets {
            store.send(.deleteAlarm(side, id: profile.alarms[index].id))
        }
    }
}
