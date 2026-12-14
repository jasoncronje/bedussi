import Foundation

/// A wall-clock time with no date, in minutes after midnight.
public struct TimeOfDay: Codable, Hashable, Sendable, Comparable {
    public static let minutesPerDay = 1440

    public var minutes: Int

    public init(minutes: Int) {
        self.minutes = ((minutes % Self.minutesPerDay) + Self.minutesPerDay) % Self.minutesPerDay
    }

    public init(hour: Int, minute: Int = 0) {
        self.init(minutes: hour * 60 + minute)
    }

    public init(date: Date, calendar: Calendar = .current) {
        let parts = calendar.dateComponents([.hour, .minute], from: date)
        self.init(hour: parts.hour ?? 0, minute: parts.minute ?? 0)
    }

    public var hour: Int { minutes / 60 }
    public var minute: Int { minutes % 60 }

    public static func < (lhs: TimeOfDay, rhs: TimeOfDay) -> Bool {
        lhs.minutes < rhs.minutes
    }

    /// Minutes from `other` forward to this time, wrapping past midnight.
    public func minutes(after other: TimeOfDay) -> Int {
        (minutes - other.minutes + Self.minutesPerDay) % Self.minutesPerDay
    }

    /// This time on the calendar day containing `day`.
    public func date(on day: Date, calendar: Calendar = .current) -> Date {
        // Match the hub across DST: 02:30 in a one-hour gap becomes 03:30.
        var parts = calendar.dateComponents([.era, .year, .month, .day], from: day)
        parts.hour = hour
        parts.minute = minute
        return calendar.date(from: parts) ?? calendar.startOfDay(for: day).addingTimeInterval(Double(minutes) * 60)
    }
}
