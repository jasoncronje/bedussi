import BedussiKit
import Foundation

extension TimeOfDay {
    /// The time the way this phone writes times.
    var text: String {
        date(on: .now).formatted(date: .omitted, time: .shortened)
    }
}

extension DailyPrime.Result {
    /// "Primed today at 14:00", "Skipped yesterday: the left side is on",
    /// "Failed on 9 Dec: the bed didn't answer".
    func text(now: Date = .now, calendar: Calendar = .current) -> String {
        let day = if calendar.isDate(at, inSameDayAs: now) {
            "today"
        } else if let yesterday = calendar.date(byAdding: .day, value: -1, to: now), calendar.isDate(at, inSameDayAs: yesterday) {
            "yesterday"
        } else {
            "on \(at.formatted(.dateTime.day().month(.abbreviated)))"
        }
        switch outcome {
        case .ran:
            return "Primed \(day) at \(at.formatted(date: .omitted, time: .shortened))"
        case .skipped:
            return reason.map { "Skipped \(day): \($0)" } ?? "Skipped \(day)"
        case .failed:
            return reason.map { "Failed \(day): \($0)" } ?? "Failed \(day)"
        }
    }
}

extension Alarm {
    var daysText: String {
        let weekdays5: Set<Weekday> = [.monday, .tuesday, .wednesday, .thursday, .friday]
        if weekdays.isEmpty { return "Once" }
        if weekdays.count == 7 { return "Every day" }
        if weekdays == weekdays5 { return "Weekdays" }
        if weekdays == [.saturday, .sunday] { return "Weekends" }
        return Weekday.ordered().filter(weekdays.contains).map { $0.shortName() }.joined(separator: ", ")
    }
}

extension Zone {
    var name: String {
        switch self {
        case .left: "Left side"
        case .right: "Right side"
        case .both: "Both sides"
        }
    }

    /// "the left side", for a sentence.
    var phrase: String {
        switch self {
        case .left: "the left side"
        case .right: "the right side"
        case .both: "both sides"
        }
    }
}

extension NightPhase {
    var name: String {
        switch self {
        case .bedtime: "Bedtime"
        case .night: "Night"
        case .dawn: "Dawn"
        }
    }
}

extension TemperatureUnit {
    var name: String {
        switch self {
        case .scale: "−10 to +10"
        case .celsius: "°C"
        case .fahrenheit: "°F"
        }
    }
}

enum Countdown {
    /// "in 6 h 49 min", "in 12 min".
    static func text(to date: Date, from now: Date) -> String {
        let minutes = max(Int((date.timeIntervalSince(now) / 60).rounded(.up)), 0)
        let hours = minutes / 60
        return hours > 0 ? "in \(hours) h \(minutes % 60) min" : "in \(minutes) min"
    }

    static func minutesText(_ minutes: Int) -> String {
        minutes == 0 ? "Off" : minutes % 60 == 0 ? "\(minutes / 60) h" : "\(minutes) min"
    }
}
