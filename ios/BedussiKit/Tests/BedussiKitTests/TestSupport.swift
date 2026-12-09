import Foundation

/// A fixed calendar so tests do not depend on where they run.
let utc: Calendar = {
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = TimeZone(identifier: "UTC") ?? .gmt
    calendar.firstWeekday = 2
    return calendar
}()

/// A UTC date. 2026-12-07 is a Monday.
func date(_ day: Int, _ hour: Int, _ minute: Int = 0, second: Int = 0) -> Date {
    utc.date(from: DateComponents(year: 2026, month: 12, day: day, hour: hour, minute: minute, second: second)) ?? .distantPast
}
