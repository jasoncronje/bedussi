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
        Screen(title: "Bedtime", isClear: true) {
            TimelineView(.everyMinute) { context in
                nightPreview(now: context.date)
            }
            Divider()
            Text("Routines")
                .font(.title2.bold())
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.top, 24)
                .padding(.bottom, 12)
            VStack(spacing: 0) {
                ForEach(profile.bedtimeRoutines) { routine in
                    routineRow(routine)
                    Divider()
                }
                Button(action: addRoutine) {
                    Label("Add routine", systemImage: "plus")
                        .font(.body.weight(.medium))
                        .frame(maxWidth: .infinity, minHeight: 56)
                        .contentShape(.rect)
                }
                .foregroundStyle(BedtimeStyle.accent)
            }
            .bedtimePanel()
            Button { isPickingUsual = true } label: {
                Row(title: "Usual bedtime", subtitle: "When no routine runs", showsLine: false) {
                    RowValue(profile.night.bedtime.text)
                }
                .padding(.vertical, 14)
                .padding(.horizontal, 4)
            }
            .buttonStyle(.plain)
        }
        .background(BedtimeStyle.ground.ignoresSafeArea())
        .toolbarBackground(.hidden, for: .navigationBar)
        .toolbarColorScheme(.dark, for: .navigationBar)
        .environment(\.colorScheme, .dark)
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

        return VStack(spacing: 0) {
            BedtimeDays(selection: [day], multiple: false) { selected = $0 }
            Button { editNight(routine) } label: {
                VStack(alignment: .leading, spacing: 5) {
                    Text(calendar.isDate(date, inSameDayAs: now) ? "Tonight" : "\(day.name()) night")
                        .font(.subheadline.weight(.medium))
                        .foregroundStyle(.white.opacity(0.85))
                    BedtimeClock(time: time)
                    HStack(spacing: 5) {
                        Text(routine?.title ?? "Usual bedtime")
                        Image(systemName: "chevron.right").font(.caption.bold())
                    }
                    .font(.body.weight(.semibold))
                }
                .padding(.leading, 4)
                .padding(.vertical, 28)
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            HStack(spacing: 0) {
                summary(.temperature, unit.formatted(level: profile.bedtimeLevel(for: routine)))
                if store.movesBaseBySchedule && !snapshot.presets.isEmpty {
                    Divider().frame(height: 44)
                    summary(.elevation, snapshot.presetTitle(preset))
                }
                if !snapshot.soundscapes.isEmpty {
                    Divider().frame(height: 44)
                    summary(.audio, snapshot.audioTitle(audio))
                }
            }
            .padding(.bottom, 22)
            .contentShape(.rect)
            .onTapGesture { editNight(routine) }
        }
        .foregroundStyle(.white)
        .background(alignment: .top) {
            BedtimeSky()
                .padding(.horizontal, -16)
                .padding(.top, -130)
                .frame(height: 235)
        }
    }

    private func editNight(_ routine: BedtimeRoutine?) {
        if let routine { editing = routine } else { isPickingUsual = true }
    }

    private func summary(_ setting: BedtimeSetting, _ value: String) -> some View {
        VStack(spacing: 8) {
            setting.icon
            Text(value).font(.subheadline).multilineTextAlignment(.center)
        }
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(setting.rawValue)
        .accessibilityValue(value)
    }

    private func routineRow(_ routine: BedtimeRoutine) -> some View {
        HStack {
            Button { editing = routine } label: {
                VStack(alignment: .leading, spacing: 5) {
                    Text(routine.title).font(.headline)
                    Text("\(routine.daysText) · \(routine.bedtime.text)")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, minHeight: 76, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityHint("Edit routine")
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
            .labelsHidden()
            .tint(Theme.cool)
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
