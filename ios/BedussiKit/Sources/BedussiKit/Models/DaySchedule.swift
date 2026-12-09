import Foundation

/// One night's plan. It belongs to the day the night starts on, and may run past midnight.
public struct DaySchedule: Codable, Equatable, Sendable {
    public var isEnabled: Bool
    /// The side turns on here, at `bedtimeLevel`.
    public var bedtime: TimeOfDay
    public var bedtimeLevel: Int
    /// The side turns off here.
    public var wake: TimeOfDay
    public var phases: [SchedulePhase]

    public init(
        isEnabled: Bool = false,
        bedtime: TimeOfDay = TimeOfDay(hour: 22),
        bedtimeLevel: Int = -10,
        wake: TimeOfDay = TimeOfDay(hour: 7),
        phases: [SchedulePhase] = []
    ) {
        self.isEnabled = isEnabled
        self.bedtime = bedtime
        self.bedtimeLevel = bedtimeLevel
        self.wake = wake
        self.phases = phases
    }

    /// Minutes from bedtime to wake.
    public var durationMinutes: Int {
        wake.minutes(after: bedtime)
    }

    /// Phases that fall inside the night, in the order they happen.
    public var orderedPhases: [SchedulePhase] {
        phases
            .filter { $0.start.minutes(after: bedtime) < durationMinutes }
            .sorted { $0.start.minutes(after: bedtime) < $1.start.minutes(after: bedtime) }
    }

    /// The level this night asks for `minutes` after bedtime, or nil outside the night.
    public func level(minutesAfterBedtime minutes: Int) -> Int? {
        guard isEnabled, minutes >= 0, minutes < durationMinutes else { return nil }
        return orderedPhases.last { $0.start.minutes(after: bedtime) <= minutes }?.level ?? bedtimeLevel
    }
}
