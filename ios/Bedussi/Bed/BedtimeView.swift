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

/// Bedtime: this week's bedtimes, the routines that set them, and the usual
/// bedtime for nights no routine covers.
struct BedtimeView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var editing: BedtimeRoutine?
    @State private var isPickingUsual = false
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @Environment(BedStore.self) private var store

    var body: some View {
        Screen(title: "Bedtime", mood: .cool) {
            WeekStrip(profile: profile)

            SectionLabel("Routines")
            Panel {
                ForEach(Array(profile.bedtimeRoutines.enumerated()), id: \.element.id) { index, routine in
                    HStack {
                        Button {
                            editing = routine
                        } label: {
                            Row(title: routine.title, subtitle: "\(routine.bedtime.text) · \(routine.daysText)\n\(summary(routine))", showsLine: index > 0)
                        }
                        .buttonStyle(.plain)
                        .accessibilityHint("Edits this routine")
                        Toggle(routine.title, isOn: Binding(get: { routine.isEnabled }, set: { isOn in
                            store.save(profile) { profile in
                                guard let i = profile.bedtimeRoutines.firstIndex(where: { $0.id == routine.id }) else { return }
                                profile.bedtimeRoutines[i].isEnabled = isOn
                                // Switched on, it takes its days back from the others.
                                if isOn { profile.bedtimeRoutines.release(routine.weekdays, except: routine.id) }
                            }
                        }))
                        .labelsHidden()
                        .tint(Theme.cool)
                    }
                }
                Button {
                    // The first is weeknights: the evenings before a workday.
                    let isFirst = profile.bedtimeRoutines.isEmpty
                    editing = BedtimeRoutine(
                        name: isFirst ? "Weeknights" : "",
                        weekdays: isFirst ? [.sunday, .monday, .tuesday, .wednesday, .thursday]
                            : Set(Weekday.allCases).subtracting(profile.bedtimeRoutines.takenDays(except: nil)),
                        bedtime: profile.night.bedtime
                    )
                } label: {
                    Row(title: "Add routine", showsLine: !profile.bedtimeRoutines.isEmpty) {
                        Image(systemName: "plus")
                    }
                }
                .buttonStyle(.plain)
            }

            SectionLabel("Other nights")
            Panel {
                Button {
                    isPickingUsual = true
                } label: {
                    Row(title: "Usual bedtime", subtitle: usualSubtitle, showsLine: false) {
                        RowValue(profile.night.bedtime.text)
                    }
                }
                .buttonStyle(.plain)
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

    /// The days the usual bedtime still has, and what it does.
    private var usualSubtitle: String {
        let free = Set(Weekday.allCases).subtracting(profile.bedtimeRoutines.takenDays(except: nil))
        let days = free.isEmpty ? "No nights left" : (free.count == 7 ? "Every night" : Weekday.text(for: free))
        return "\(days) · starts at \(unit.formatted(level: profile.night.bedtimeLevel))"
    }

    private func summary(_ routine: BedtimeRoutine) -> String {
        let temperature = routine.bedtimeLevel.map { unit.formatted(level: $0) } ?? "Usual temperature"
        let elevation = routine.basePresetID.flatMap { id in snapshot.presets.first { $0.id == id }?.name } ?? "No move"
        let sound = routine.audio.map { snapshot.soundName($0.soundID) ?? $0.soundID.capitalized } ?? "No sound"
        return [temperature, elevation, sound].joined(separator: " · ")
    }
}

/// The week's evenings, each with its bedtime; tonight stands out.
private struct WeekStrip: View {
    let profile: Profile

    var body: some View {
        let calendar = Calendar.current
        let tonight = profile.nextNight(after: .now)
        HStack(spacing: 4) {
            ForEach(Weekday.ordered(for: calendar)) { day in
                let evening = Self.evening(day, calendar: calendar)
                let night = profile.night(onEvening: evening, calendar: calendar)
                let isTonight = tonight.map { calendar.isDate($0.bedtime, inSameDayAs: night.bedtime) } ?? false
                VStack(spacing: 5) {
                    Text(calendar.veryShortWeekdaySymbols[day.rawValue - 1])
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(isTonight ? Theme.ink : Theme.faint)
                    Text(night.bedtime.formatted(.dateTime.hour(.defaultDigits(amPM: .omitted)).minute()))
                        .font(.subheadline.weight(.semibold).monospacedDigit())
                        .foregroundStyle(night.routine == nil ? Theme.dim : Theme.ink)
                        .minimumScaleFactor(0.7)
                        .lineLimit(1)
                    Circle()
                        .fill(night.routine == nil ? .clear : Theme.dim)
                        .frame(width: 4, height: 4)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 10)
                .background(isTonight ? Theme.key : .clear, in: .rect(cornerRadius: 10))
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("\(day.name()), \(night.bedtime.formatted(date: .omitted, time: .shortened))\(night.routine.map { ", \($0.title)" } ?? "")")
            }
        }
        .padding(.top, 8)
    }

    /// This week's (or next week's, once passed) evening of `day`.
    private static func evening(_ day: Weekday, calendar: Calendar) -> Date {
        let today = calendar.startOfDay(for: .now)
        let offset = (day.rawValue - Weekday(date: today, calendar: calendar).rawValue + 7) % 7
        return calendar.date(byAdding: .day, value: offset, to: today) ?? today
    }
}

/// Everything one routine does.
struct RoutineEditor: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var routine: BedtimeRoutine
    @State private var date: Date
    @State private var isConfirmingDelete = false
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    init(snapshot: HubSnapshot, profile: Profile, routine: BedtimeRoutine) {
        self.snapshot = snapshot
        self.profile = profile
        _routine = State(initialValue: routine)
        _date = State(initialValue: routine.bedtime.date(on: .now))
    }

    private var isNew: Bool {
        !profile.bedtimeRoutines.contains { $0.id == routine.id }
    }

    /// Days other enabled routines have: picking one moves it here.
    private var taken: Set<Weekday> {
        profile.bedtimeRoutines.takenDays(except: routine.id)
    }

    var body: some View {
        NavigationStack {
            Screen {
                Panel {
                    TextField("Name", text: $routine.name, prompt: Text("Name").foregroundStyle(Theme.faint))
                        .frame(minHeight: 56)
                        .submitLabel(.done)
                }

                DatePicker("Bedtime", selection: $date, displayedComponents: .hourAndMinute)
                    .datePickerStyle(.wheel)
                    .labelsHidden()
                    .padding(.top, 8)

                WeekdayRow(weekdays: $routine.weekdays, taken: taken)
                    .padding(.top, 8)
                if !moved.isEmpty {
                    Text("Saving moves \(Weekday.text(for: moved)) here.")
                        .font(.footnote)
                        .foregroundStyle(Theme.dim)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 20)
                        .padding(.top, 4)
                }

                SectionLabel("Temperature")
                Panel {
                    SwitchRow(
                        isOn: Binding(get: { routine.bedtimeLevel != nil }, set: { routine.bedtimeLevel = $0 ? profile.night.bedtimeLevel : nil }),
                        title: "Own temperature",
                        subtitle: routine.bedtimeLevel == nil ? "Uses your usual \(unit.formatted(level: profile.night.bedtimeLevel))" : "For Bedtime; Night and Dawn stay usual",
                        showsLine: false
                    )
                    if let level = routine.bedtimeLevel {
                        Row(title: "At bedtime") {
                            HStack(spacing: 0) {
                                GlassKey(symbol: "minus", label: "Cooler", size: 44) {
                                    routine.bedtimeLevel = unit.stepped(level: level, by: -1, limits: snapshot.limits)
                                }
                                Text(unit.formatted(level: level))
                                    .font(.numeral(28))
                                    .foregroundStyle(level == 0 ? Theme.ink : Theme.temperature(level))
                                    .contentTransition(.numericText(value: Double(level)))
                                    .animation(.snappy(duration: 0.25), value: level)
                                    .frame(width: 64)
                                GlassKey(symbol: "plus", label: "Warmer", size: 44) {
                                    routine.bedtimeLevel = unit.stepped(level: level, by: 1, limits: snapshot.limits)
                                }
                            }
                        }
                        .frame(minHeight: 72)
                    }
                }
                .animation(.snappy(duration: 0.25), value: routine.bedtimeLevel != nil)

                if !snapshot.presets.isEmpty, store.movesBaseBySchedule {
                    SectionLabel("Elevation")
                    Panel {
                        Menu {
                            Picker("Moves to", selection: $routine.basePresetID) {
                                Text("Don't move").tag(UUID?.none)
                                ForEach(snapshot.presets) { preset in
                                    Text(preset.name).tag(Optional(preset.id))
                                }
                            }
                        } label: {
                            Row(title: "Moves to", showsLine: false) {
                                RowValue(snapshot.presets.first { $0.id == routine.basePresetID }?.name ?? "Don't move")
                            }
                        }
                        .buttonStyle(.plain)
                    }
                }

                if !snapshot.soundscapes.isEmpty {
                    SectionLabel("Audio")
                    Panel {
                        Menu {
                            Picker("Plays", selection: Binding(get: { routine.audio?.soundID }, set: { id in
                                routine.audio = id.map { BedtimeRoutine.Audio(soundID: $0, minutes: routine.audio?.minutes ?? 30) }
                            })) {
                                Text("Nothing").tag(String?.none)
                                ForEach(snapshot.soundscapes) { sound in
                                    Text(sound.name).tag(Optional(sound.id))
                                }
                            }
                        } label: {
                            Row(title: "Plays", showsLine: false) {
                                RowValue(routine.audio.map { snapshot.soundName($0.soundID) ?? $0.soundID.capitalized } ?? "Nothing")
                            }
                        }
                        .buttonStyle(.plain)
                        if let audio = routine.audio {
                            Menu {
                                Picker("Stop after", selection: Binding(get: { audio.minutes }, set: { routine.audio?.minutes = $0 })) {
                                    ForEach([15, 30, 45, 60, 120, 0], id: \.self) { minutes in
                                        Text(Countdown.stopAfterText(minutes)).tag(minutes)
                                    }
                                }
                            } label: {
                                Row(title: "Stop after") {
                                    RowValue(Countdown.stopAfterText(audio.minutes))
                                }
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }

                if !isNew {
                    Panel {
                        Button(role: .destructive) {
                            isConfirmingDelete = true
                        } label: {
                            Text("Delete routine")
                                .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                                .contentShape(.rect)
                        }
                        .confirmationDialog("Delete this routine?", isPresented: $isConfirmingDelete, titleVisibility: .visible) {
                            Button("Delete", role: .destructive) {
                                store.save(profile) { $0.bedtimeRoutines.removeAll { $0.id == routine.id } }
                                dismiss()
                            }
                        }
                    }
                    .padding(.top, 28)
                }
            }
            .navigationTitle(isNew ? "New routine" : routine.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", role: .cancel) {
                        dismiss()
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done", action: save)
                        .disabled(routine.weekdays.isEmpty)
                }
            }
        }
    }

    /// Days picked here that another routine has now.
    private var moved: Set<Weekday> {
        routine.isEnabled ? routine.weekdays.intersection(taken) : []
    }

    private func save() {
        routine.bedtime = TimeOfDay(date: date)
        routine.name = routine.name.trimmingCharacters(in: .whitespacesAndNewlines)
        let saved = routine
        store.save(profile) { profile in
            if saved.isEnabled { profile.bedtimeRoutines.release(saved.weekdays, except: saved.id) }
            if let index = profile.bedtimeRoutines.firstIndex(where: { $0.id == saved.id }) {
                profile.bedtimeRoutines[index] = saved
            } else {
                profile.bedtimeRoutines.append(saved)
            }
        }
        dismiss()
    }
}

extension [BedtimeRoutine] {
    /// Days enabled routines other than `id` have.
    func takenDays(except id: UUID?) -> Set<Weekday> {
        filter { $0.isEnabled && $0.id != id }.reduce(into: []) { $0.formUnion($1.weekdays) }
    }

    /// Takes `days` away from every routine but `id`.
    mutating func release(_ days: Set<Weekday>, except id: UUID) {
        for i in indices where self[i].id != id {
            self[i].weekdays.subtract(days)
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
