import Foundation

public struct WeeklySchedule: Codable, Equatable, Sendable {
    private var days: [Int: DaySchedule]

    public init(days: [Weekday: DaySchedule] = [:]) {
        self.days = Dictionary(uniqueKeysWithValues: days.map { ($0.key.rawValue, $0.value) })
    }

    public subscript(day: Weekday) -> DaySchedule {
        get { days[day.rawValue] ?? DaySchedule() }
        set { days[day.rawValue] = newValue }
    }

    /// The level the schedule asks for at `now`, or nil when no night is running.
    /// Looks at the night that started today, then the one that started yesterday.
    public func level(at now: Date, calendar: Calendar = .current) -> Int? {
        for dayOffset in [0, -1] {
            guard let day = calendar.date(byAdding: .day, value: dayOffset, to: now) else { continue }
            let schedule = self[Weekday(date: day, calendar: calendar)]
            let start = schedule.bedtime.date(on: day, calendar: calendar)
            let minutes = Int((now.timeIntervalSince(start) / 60).rounded(.down))
            if let level = schedule.level(minutesAfterBedtime: minutes) {
                return level
            }
        }
        return nil
    }
}
