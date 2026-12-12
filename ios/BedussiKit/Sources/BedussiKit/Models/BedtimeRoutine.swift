import Foundation

/// A bedtime routine: on the evenings it repeats, it sets the night's
/// bedtime and, if it says so, Bedtime's level, the Base's position and a
/// sound. A night no routine covers runs on the profile's own bedtime,
/// level, `base` and `audio`. Matches the hub's `schedule/routines.rs`.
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
    public var routine: BedtimeRoutine?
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
    public func night(onEvening evening: Date, calendar: Calendar = .current) -> ScheduledNight {
        let routine = routine(onEvening: evening, calendar: calendar)
        let time = routine?.bedtime ?? night.bedtime
        let day = time.minutes < 12 * 60 ? calendar.date(byAdding: .day, value: 1, to: evening) ?? evening : evening
        return ScheduledNight(bedtime: time.date(on: day, calendar: calendar), routine: routine)
    }

    /// Nights whose bedtimes fall within about a day either side of `now`, earliest first.
    public func nights(near now: Date, calendar: Calendar = .current) -> [ScheduledNight] {
        (-2...1)
            .compactMap { calendar.date(byAdding: .day, value: $0, to: now) }
            .map { night(onEvening: $0, calendar: calendar) }
            .sorted { $0.bedtime < $1.bedtime }
    }

    /// The first scheduled night whose bedtime is after `now`.
    public func nextNight(after now: Date, calendar: Calendar = .current) -> ScheduledNight? {
        if let next = nights(near: now, calendar: calendar).first(where: { $0.bedtime > now }) { return next }
        let tomorrow = now.addingTimeInterval(24 * 3600)
        return nights(near: tomorrow, calendar: calendar).first { $0.bedtime > now }
    }

    /// Bedtime's level on a night `routine` sets, or the profile's.
    public func bedtimeLevel(for routine: BedtimeRoutine?) -> Int {
        routine?.bedtimeLevel ?? night.bedtimeLevel
    }

    /// The Base preset to move to at the bedtime of a night `routine` sets.
    public func bedtimePresetID(for routine: BedtimeRoutine?) -> UUID? {
        if let routine { return routine.basePresetID }
        return base.movesAtBedtime ? base.bedtimePresetID : nil
    }

    /// The sound and sleep timer at the bedtime of a night `routine` sets.
    public func bedtimeSound(for routine: BedtimeRoutine?) -> BedtimeRoutine.Audio? {
        if let routine { return routine.audio }
        guard audio.playsAtBedtime, let soundID = audio.soundID else { return nil }
        return BedtimeRoutine.Audio(soundID: soundID, minutes: audio.minutes)
    }
}
