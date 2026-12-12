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
        weekdays.isEmpty ? "Once" : Weekday.text(for: weekdays)
    }
}

extension Weekday {
    /// "Every day", "Weekdays", "Weekends", or the days: "Mon, Tue".
    static func text(for weekdays: Set<Weekday>) -> String {
        let weekdays5: Set<Weekday> = [.monday, .tuesday, .wednesday, .thursday, .friday]
        if weekdays.count == 7 { return "Every day" }
        if weekdays == weekdays5 { return "Weekdays" }
        if weekdays == [.saturday, .sunday] { return "Weekends" }
        // Runs of three or more days in a row read "Sun to Thu".
        var runs: [[Weekday]] = []
        for day in Weekday.ordered() {
            if weekdays.contains(day) {
                if let last = runs.last?.last, (last.rawValue % 7) + 1 == day.rawValue { runs[runs.count - 1].append(day) } else { runs.append([day]) }
            }
        }
        return runs.map { run in
            run.count >= 3 ? "\(run[0].shortName()) to \(run[run.count - 1].shortName())" : run.map { $0.shortName() }.joined(separator: ", ")
        }.joined(separator: ", ")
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

    /// A sleep timer: "Never" for 0 (plays until stopped), else `minutesText`.
    static func stopAfterText(_ minutes: Int) -> String {
        minutes == 0 ? "Never" : minutesText(minutes)
    }
}

enum Span {
    /// "15 min", "3 h", "3 h 20 min": a length of time set in minutes.
    static func text(minutes: Int) -> String {
        let hours = minutes / 60, rest = minutes % 60
        if hours == 0 { return "\(rest) min" }
        return rest == 0 ? "\(hours) h" : "\(hours) h \(rest) min"
    }

    /// "7:52": hours and minutes in bed, as on the Sleep screen.
    static func clock(minutes: Int) -> String {
        "\(minutes / 60):\((minutes % 60).formatted(.number.precision(.integerLength(2))))"
    }
}

extension SleepSession.Kind {
    var name: String {
        self == .night ? "Night" : "Nap"
    }

    var symbol: String {
        self == .night ? "moon" : "sun.max"
    }
}

extension SleepSession {
    /// "23:05 to 07:00".
    var timesText: String {
        "\(bedIn.formatted(.dateTime.hour().minute())) to \(bedOut.formatted(.dateTime.hour().minute()))"
    }

    /// The day it ended, on this phone's calendar: the hub's wake date
    /// where it sent one.
    func wakeDay(calendar: Calendar = .current) -> Date {
        let parts = date.split(separator: "-").compactMap { Int($0) }
        if parts.count == 3, let day = calendar.date(from: DateComponents(year: parts[0], month: parts[1], day: parts[2])) {
            return day
        }
        return calendar.startOfDay(for: bedOut)
    }

    /// "1 exit, 8 min out", or "No exits".
    var exitsText: String {
        guard exits > 0 else { return "No exits" }
        return "\(exits) \(exits == 1 ? "exit" : "exits"), \(Span.text(minutes: max(Int(exitMs / 60_000), 1))) out"
    }
}

extension SleepSession.Original {
    /// "23:05 to 07:00".
    var timesText: String {
        "\(bedIn.formatted(.dateTime.hour().minute())) to \(bedOut.formatted(.dateTime.hour().minute()))"
    }
}

extension BedMode {
    var name: String {
        switch self {
        case .twoSleepers: "Two sleepers"
        case .leftOnly: "Left side only"
        case .rightOnly: "Right side only"
        case .oneSleeper: "One sleeper, both sides"
        }
    }

    /// For a sentence: "two sleepers, a side each".
    var phrase: String {
        switch self {
        case .twoSleepers: "two sleepers, a side each"
        case .leftOnly: "the left side only"
        case .rightOnly: "the right side only"
        case .oneSleeper: "one sleeper across both sides"
        }
    }
}

extension BedModeSetting {
    var name: String {
        switch self {
        case .auto: "Automatic"
        case .mode(let mode): mode.name
        }
    }
}

extension SessionRebuild.Run {
    /// "Rebuilt today at 14:02", "Failed yesterday at 09:10".
    func headline(now: Date = .now, calendar: Calendar = .current) -> String {
        let day = if calendar.isDate(at, inSameDayAs: now) {
            "today"
        } else if let yesterday = calendar.date(byAdding: .day, value: -1, to: now), calendar.isDate(at, inSameDayAs: yesterday) {
            "yesterday"
        } else {
            "on \(at.formatted(.dateTime.day().month(.abbreviated)))"
        }
        return "\(error == nil ? "Rebuilt" : "Failed") \(day) at \(at.formatted(date: .omitted, time: .shortened))"
    }

    /// Why it ran and what it did: "After a settings change: 1 added, 2
    /// changed, 41 the same. 1 left alone: edited, deleted or imported."
    /// For a failure, the hub's reason.
    var detail: String {
        if let error { return error.prefix(1).uppercased() + error.dropFirst() }
        let why = switch reason {
        case "settings": "After a settings change: "
        case "hindsight": "After a night or nap ended: "
        default: ""
        }
        var parts: [String] = []
        if added > 0 { parts.append("\(added) added") }
        if changed > 0 { parts.append("\(changed) changed") }
        if removed > 0 { parts.append("\(removed) removed") }
        if unchanged > 0 { parts.append("\(unchanged) the same") }
        var text = parts.isEmpty ? "nothing to rebuild" : parts.joined(separator: ", ")
        if self.protected > 0 { text += ". \(self.protected) left alone: edited, deleted or imported" }
        text = why + text + "."
        return text.prefix(1).uppercased() + text.dropFirst()
    }
}
