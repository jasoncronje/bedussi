import Foundation

/// Raw values match `Calendar`'s weekday numbers: 1 is Sunday.
public enum Weekday: Int, Codable, CaseIterable, Sendable, Identifiable, Comparable {
    case sunday = 1, monday, tuesday, wednesday, thursday, friday, saturday

    public var id: Self { self }

    public init(date: Date, calendar: Calendar = .current) {
        self = Weekday(rawValue: calendar.component(.weekday, from: date)) ?? .sunday
    }

    public static func < (lhs: Weekday, rhs: Weekday) -> Bool {
        lhs.rawValue < rhs.rawValue
    }

    /// All seven days, starting on the calendar's first weekday.
    public static func ordered(for calendar: Calendar = .current) -> [Weekday] {
        let first = calendar.firstWeekday
        return allCases.sorted { ($0.rawValue - first + 7) % 7 < ($1.rawValue - first + 7) % 7 }
    }

    public func name(_ calendar: Calendar = .current) -> String {
        calendar.weekdaySymbols[rawValue - 1]
    }

    public func shortName(_ calendar: Calendar = .current) -> String {
        calendar.shortWeekdaySymbols[rawValue - 1]
    }
}
