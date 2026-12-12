import BedussiKit
import SwiftUI

struct BedtimeRow: View {
    let profile: Profile
    let now: Date
    var showsLine = true

    var body: some View {
        let next = profile.nextNight(after: now)
        NavigationLink(value: Route.bedtime) {
            Row(title: "Bedtime", subtitle: next.map { "\($0.bedtime.formatted(.dateTime.weekday(.wide))) · \($0.routine.title)" }, showsLine: showsLine) {
                RowValue(next.map { $0.bedtime.formatted(date: .omitted, time: .shortened) } ?? "Off")
            }
        }
        .buttonStyle(.plain)
    }
}

struct BedtimeView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var editing: BedtimeRoutine?
    @State private var enabling: BedtimeRoutine?
    @Environment(BedStore.self) private var store

    var body: some View {
        Screen(title: "Bedtime", mood: .cool) {
            if profile.bedtimeRoutines.isEmpty {
                ContentUnavailableView {
                    Label("No bedtime schedules", systemImage: "moon")
                } actions: {
                    Button("Add schedule", action: addRoutine)
                }
                .padding(.top, 80)
            }
            ForEach(profile.bedtimeRoutines) { routine in
                routineRow(routine)
            }
        }
        .toolbar {
            if !profile.bedtimeRoutines.isEmpty {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Add schedule", systemImage: "plus", action: addRoutine)
                }
            }
        }
        .sheet(item: $editing) { routine in
            RoutineEditor(snapshot: snapshot, profile: profile, routine: routine)
        }
    }

    private func routineRow(_ routine: BedtimeRoutine) -> some View {
        let detail = routine.name.isEmpty ? routine.daysText : "\(routine.name) · \(routine.daysText)"
        return ScheduleCard(time: routine.bedtime, detail: detail, isEnabled: routine.isEnabled,
                            hint: "Edits this schedule", edit: { editing = routine }) {
            Toggle(routine.title, isOn: Binding(get: { routine.isEnabled }, set: { enabled in
                var changed = routine
                changed.isEnabled = enabled
                if enabled && routine.weekdays.isEmpty {
                    editing = changed
                } else if enabled && !profile.bedtimeRoutines.moves(for: changed).isEmpty {
                    enabling = changed
                } else {
                    save(changed)
                }
            }))
            .confirmationDialog("Enable \(routine.title)?", isPresented: Binding(
                get: { enabling?.id == routine.id },
                set: { if !$0 { enabling = nil } }
            ), titleVisibility: .visible, presenting: enabling) { changed in
                Button("Enable") { save(changed) }
                Button("Cancel", role: .cancel) {}
            } message: { changed in
                Text(profile.bedtimeRoutines.moves(for: changed))
            }
        }
    }

    private func save(_ routine: BedtimeRoutine) {
        store.save(profile) { $0.bedtimeRoutines.apply(routine) }
    }

    private func addRoutine() {
        let routines = profile.bedtimeRoutines
        let days: Set<Weekday> = routines.isEmpty
            ? [.sunday, .monday, .tuesday, .wednesday, .thursday]
            : Set(Weekday.allCases).subtracting(routines.filter(\.isEnabled).flatMap(\.weekdays))
        editing = BedtimeRoutine(name: routines.isEmpty ? "Weeknights" : "", weekdays: days)
    }
}

extension [BedtimeRoutine] {
    func moves(for routine: BedtimeRoutine) -> String {
        guard routine.isEnabled else { return "" }
        return compactMap { other -> String? in
            guard other.id != routine.id, other.isEnabled else { return nil }
            let moved = other.weekdays.intersection(routine.weekdays)
            guard !moved.isEmpty else { return nil }
            return "Saving moves \(Weekday.text(for: moved)) from \(other.title) to \(routine.title)."
        }.joined(separator: "\n")
    }

    mutating func apply(_ routine: BedtimeRoutine) {
        if routine.isEnabled {
            for i in indices where self[i].id != routine.id {
                self[i].weekdays.subtract(routine.weekdays)
            }
        }
        if let index = firstIndex(where: { $0.id == routine.id }) {
            self[index] = routine
        } else {
            append(routine)
        }
    }
}

extension BedtimeRoutine {
    /// Its name, or its days when it has none.
    var title: String {
        name.isEmpty ? daysText : name
    }

    var daysText: String {
        weekdays.isEmpty ? "No days" : Weekday.text(for: weekdays)
    }
}
