import Foundation

public struct Alarm: Codable, Equatable, Sendable, Identifiable {
    public var id: UUID
    public var time: TimeOfDay
    /// Empty means once: the alarm fires at the next `time`, then switches itself off.
    public var weekdays: Set<Weekday>
    public var isEnabled: Bool

    public var vibrates: Bool
    /// 1 to 100.
    public var vibrationIntensity: Int
    public var vibrationPattern: VibrationPattern

    /// The bed warms to `thermalWakeLevel` this many minutes before `time`. 0 turns it off.
    public var thermalWakeMinutes: Int
    public var thermalWakeLevel: Int

    /// A soundscape played through the speaker. Nil is silent.
    public var soundID: String?
    /// The sound's volume, 0 to 100, apart from the speaker's (sleep
    /// sounds) volume. Nil plays at the speaker's volume.
    public var soundVolume: Int?

    public init(
        id: UUID = UUID(),
        time: TimeOfDay = TimeOfDay(hour: 7),
        weekdays: Set<Weekday> = [],
        isEnabled: Bool = true,
        vibrates: Bool = true,
        vibrationIntensity: Int = 50,
        vibrationPattern: VibrationPattern = .rise,
        thermalWakeMinutes: Int = 20,
        thermalWakeLevel: Int = 30,
        soundID: String? = nil,
        soundVolume: Int? = nil
    ) {
        self.id = id
        self.time = time
        self.weekdays = weekdays
        self.isEnabled = isEnabled
        self.vibrates = vibrates
        self.vibrationIntensity = vibrationIntensity
        self.vibrationPattern = vibrationPattern
        self.thermalWakeMinutes = thermalWakeMinutes
        self.thermalWakeLevel = thermalWakeLevel
        self.soundID = soundID
        self.soundVolume = soundVolume
    }

    /// The first time this alarm rings strictly after `date`, or nil when it is off.
    public func nextFireDate(after date: Date, calendar: Calendar = .current) -> Date? {
        guard isEnabled else { return nil }
        for dayOffset in 0...7 {
            guard let day = calendar.date(byAdding: .day, value: dayOffset, to: date) else { continue }
            let candidate = time.date(on: day, calendar: calendar)
            guard candidate > date else { continue }
            if weekdays.isEmpty || weekdays.contains(Weekday(date: candidate, calendar: calendar)) {
                return candidate
            }
        }
        return nil
    }
}
