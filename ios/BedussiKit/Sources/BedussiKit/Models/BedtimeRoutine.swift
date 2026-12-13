import Foundation

/// A bedtime routine: on the evenings it repeats, it sets the night's
/// bedtime and, if it says so, Bedtime's level, the Base's position and a
/// sound. Matches the hub's `schedule/routines.rs`.
public struct BedtimeRoutine: Codable, Equatable, Sendable, Identifiable {
    public var id: UUID
    public var name: String
    /// The evenings its nights begin. A bedtime before noon falls on the
    /// next morning: Friday at 00:30 is Saturday 00:30. Empty never runs.
    public var weekdays: Set<Weekday>
    public var isEnabled: Bool
    public var bedtime: TimeOfDay
    /// The night's Bedtime level. Nil keeps the profile's.
    public var bedtimeLevel: Int?
    /// The Base preset to move to at bedtime. Nil leaves the Base alone.
    public var basePresetID: UUID?
    /// The sound to play at bedtime. Nil plays nothing.
    public var audio: Audio?

    public struct Audio: Codable, Equatable, Sendable {
        public var soundID: String
        /// The sleep timer. 0 is "Never": it plays until stopped.
        public var minutes: Int

        public init(soundID: String, minutes: Int = 30) {
            self.soundID = soundID
            self.minutes = minutes
        }

        /// The sleep timer to send with `playSound`: nil plays until stopped.
        public var timerMinutes: Int? { minutes > 0 ? minutes : nil }
    }

    public init(
        id: UUID = UUID(),
        name: String = "",
        weekdays: Set<Weekday> = [],
        isEnabled: Bool = true,
        bedtime: TimeOfDay = TimeOfDay(hour: 22),
        bedtimeLevel: Int? = nil,
        basePresetID: UUID? = nil,
        audio: Audio? = nil
    ) {
        self.id = id
        self.name = name
        self.weekdays = weekdays
        self.isEnabled = isEnabled
        self.bedtime = bedtime
        self.bedtimeLevel = bedtimeLevel
        self.basePresetID = basePresetID
        self.audio = audio
    }

    private enum CodingKeys: String, CodingKey {
        case id, name, weekdays, isEnabled, bedtime, bedtimeLevel, audio
        case basePresetID = "basePresetID"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(UUID.self, forKey: .id)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""
        weekdays = try c.decodeIfPresent(Set<Weekday>.self, forKey: .weekdays) ?? []
        isEnabled = try c.decodeIfPresent(Bool.self, forKey: .isEnabled) ?? true
        bedtime = try c.decode(TimeOfDay.self, forKey: .bedtime)
        bedtimeLevel = try c.decodeIfPresent(Int.self, forKey: .bedtimeLevel)
        basePresetID = try c.decodeIfPresent(UUID.self, forKey: .basePresetID)
        audio = try c.decodeIfPresent(Audio.self, forKey: .audio)
    }
}

/// A night of a profile: its scheduled bedtime and the routine that set it.
public struct ScheduledNight: Equatable, Sendable {
    public var bedtime: Date
    public var routine: BedtimeRoutine
}

extension Profile {
    /// The profile's routines; none from a hub older than routines.
    public var bedtimeRoutines: [BedtimeRoutine] {
        get { routines ?? [] }
        set { routines = newValue }
    }

    /// The routine for the night that begins on the evening of `evening`:
    /// the first enabled one with that day.
    public func routine(onEvening evening: Date, calendar: Calendar = .current) -> BedtimeRoutine? {
        let day = Weekday(date: evening, calendar: calendar)
        return bedtimeRoutines.first { $0.isEnabled && $0.weekdays.contains(day) }
    }

    /// The night that begins on the evening of `evening`.
    public func night(onEvening evening: Date, calendar: Calendar = .current) -> ScheduledNight? {
        guard let routine = routine(onEvening: evening, calendar: calendar) else { return nil }
        let time = routine.bedtime
        let day = time.minutes < 12 * 60 ? calendar.date(byAdding: .day, value: 1, to: evening) ?? evening : evening
        return ScheduledNight(bedtime: time.date(on: day, calendar: calendar), routine: routine)
    }

    /// Nights whose bedtimes fall within about a day either side of `now`, earliest first.
    public func nights(near now: Date, calendar: Calendar = .current) -> [ScheduledNight] {
        (-2...1)
            .compactMap { calendar.date(byAdding: .day, value: $0, to: now) }
            .compactMap { night(onEvening: $0, calendar: calendar) }
            .sorted { $0.bedtime < $1.bedtime }
    }

    /// The first scheduled night whose bedtime is after `now`.
    public func nextNight(after now: Date, calendar: Calendar = .current) -> ScheduledNight? {
        // Yesterday's evening can start after midnight. Include the next weekly repeat.
        for offset in -1...7 {
            guard let evening = calendar.date(byAdding: .day, value: offset, to: now),
                  let night = night(onEvening: evening, calendar: calendar) else { continue }
            if night.bedtime > now { return night }
        }
        return nil
    }

    /// Match the hub's manual power-on level, including the lead-in before bedtime.
    public func startLevel(at now: Date, calendar: Calendar = .current) -> Int {
        let scheduled = runningNight(at: now, calendar: calendar) ?? nextNight(after: now, calendar: calendar)
        return bedtimeLevel(for: scheduled?.routine)
    }

    /// Bedtime's level on a night `routine` sets, or the profile's.
    public func bedtimeLevel(for routine: BedtimeRoutine?) -> Int {
        routine?.bedtimeLevel ?? night.bedtimeLevel
    }

    /// The Base preset to move to at the bedtime of a night `routine` sets.
    public func bedtimePresetID(for routine: BedtimeRoutine?) -> UUID? {
        routine?.basePresetID
    }

    /// The sound and sleep timer at the bedtime of a night `routine` sets.
    public func bedtimeSound(for routine: BedtimeRoutine?) -> BedtimeRoutine.Audio? {
        routine?.audio
    }
}
