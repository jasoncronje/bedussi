import BedussiKit
import SwiftUI

/// The Bedtime row on Bed and Temperature: the next night's bedtime and
/// the routine that sets it. Opens Bedtime.
struct BedtimeRow: View {
    let profile: Profile
    let now: Date
    var showsLine = true

    var body: some View {
        let next = profile.nextNight(after: now)
        NavigationLink(value: Route.bedtime) {
            Row(title: "Bedtime", subtitle: next?.routine?.title, showsLine: showsLine) {
                RowValue(next.map { $0.bedtime.formatted(date: .omitted, time: .shortened) } ?? profile.night.bedtime.text)
            }
        }
        .buttonStyle(.plain)
    }
}

struct BedtimeView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var selected: Weekday?
    @State private var editing: BedtimeRoutine?
    @State private var enabling: BedtimeRoutine?
    @State private var isPickingUsual = false
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @Environment(BedStore.self) private var store

    var body: some View {
        Screen(title: "Bedtime", mood: .cool) {
            TimelineView(.everyMinute) { context in
                nightPreview(now: context.date)
            }
            if !profile.bedtimeRoutines.isEmpty {
                SectionLabel("Routines")
                ForEach(profile.bedtimeRoutines) { routine in
                    routineRow(routine)
                }
            }
            Panel {
                Button { isPickingUsual = true } label: {
                    Row(title: "Usual bedtime", subtitle: "When no routine runs", showsLine: false) {
                        RowValue(profile.night.bedtime.text)
                    }
                }
                .buttonStyle(.plain)
            }
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button("Add routine", systemImage: "plus", action: addRoutine)
            }
        }
        .sheet(item: $editing) { routine in
            RoutineEditor(snapshot: snapshot, profile: profile, routine: routine)
        }
        .sheet(isPresented: $isPickingUsual) {
            TimeSheet(title: "Usual bedtime", time: profile.night.bedtime) { time in
                store.save(profile) { $0.night.bedtime = time }
            }
        }
    }

    private func nightPreview(now: Date) -> some View {
        // A bedtime before noon belongs to the previous evening.
        let calendar = Calendar.current
        let next = profile.nextNight(after: now)?.bedtime ?? now
        let evening = calendar.component(.hour, from: next) < 12
            ? calendar.date(byAdding: .day, value: -1, to: next) ?? next
            : next
        let day = selected ?? Weekday(date: evening)
        let offset = (day.rawValue - Weekday(date: evening).rawValue + 7) % 7
        let date = calendar.date(byAdding: .day, value: offset, to: evening) ?? evening
        let routine = profile.routine(onEvening: date)
        let time = routine?.bedtime ?? profile.night.bedtime
        let audio = profile.bedtimeSound(for: routine)
        let preset = profile.bedtimePresetID(for: routine)

        let title = calendar.isDate(date, inSameDayAs: now) ? "Tonight" : "\(day.name()) night"
        let level = profile.bedtimeLevel(for: routine)

        return VStack(spacing: 12) {
            WeekdayRow(weekdays: [day]) { selected = $0 }
            Panel {
                let preview = VStack(spacing: 0) {
                    SectionHeaderLabel(title: title, symbol: "moon", showsChevron: routine != nil) {
                        Text(time.text)
                            .font(.numeral(32, weight: .semibold))
                            .foregroundStyle(Theme.ink)
                            .lineLimit(1)
                            .minimumScaleFactor(0.75)
                            .layoutPriority(1)
                    }
                    .padding(.bottom, 8)
                    HStack(alignment: .top, spacing: 12) {
                        TonightColumn(title: "Temperature") {
                            Text(unit.formatted(level: level))
                        }
                        if store.movesBaseBySchedule && !snapshot.presets.isEmpty {
                            TonightColumn(title: "Elevation") {
                                Text(snapshot.presetTitle(preset))
                            }
                        }
                        if !snapshot.soundscapes.isEmpty {
                            TonightColumn(title: "Audio") {
                                Text(snapshot.bedtimeSoundName(audio))
                            }
                        }
                    }
                    .padding(.bottom, 12)
                    if routine != nil || audio != nil {
                        HStack {
                            if let routine { Text(routine.title) }
                            Spacer()
                            if let audio {
                                Text(snapshot.audioTitle(audio))
                                    .multilineTextAlignment(.trailing)
                            }
                        }
                        .font(.footnote)
                        .foregroundStyle(Theme.dim)
                        .padding(.bottom, 12)
                    }
                }
                if let routine {
                    Button { editing = routine } label: {
                        preview.contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityHint("Edits this routine")
                } else {
                    preview
                }
            }
        }
        .padding(.bottom, profile.bedtimeRoutines.isEmpty ? 12 : 0)
    }

    private func routineRow(_ routine: BedtimeRoutine) -> some View {
        let detail = routine.name.isEmpty ? routine.daysText : "\(routine.name) · \(routine.daysText)"
        return ScheduleCard(time: routine.bedtime, detail: detail, isEnabled: routine.isEnabled,
                            hint: "Edits this routine", edit: { editing = routine }) {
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
        editing = BedtimeRoutine(name: routines.isEmpty ? "Weeknights" : "", weekdays: days, bedtime: profile.night.bedtime)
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
