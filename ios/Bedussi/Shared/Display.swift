import BedussiKit
import Foundation

extension TimeOfDay {
    /// The time the way this phone writes times.
    var text: String {
        date(on: .now).formatted(date: .omitted, time: .shortened)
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
}

extension Zone {
    var symbol: String {
        switch self {
        case .left: "rectangle.lefthalf.filled"
        case .right: "rectangle.righthalf.filled"
        case .both: "rectangle.fill"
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

extension NightPhase {
    var symbol: String {
        switch self {
        case .bedtime: "bed.double.fill"
        case .night: "moon.stars.fill"
        case .dawn: "sunrise.fill"
        }
    }
}

extension Soundscape {
    /// The colour-free symbol the hub gave, or a waveform.
    var icon: String { symbol.isEmpty ? "waveform" : symbol }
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
