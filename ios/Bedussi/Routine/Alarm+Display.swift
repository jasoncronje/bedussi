import BedussiKit
import Foundation

extension Alarm {
    /// "Once", "Every day", "Weekdays", or the day names.
    var daysDescription: String {
        let weekdays: Set<Weekday> = [.monday, .tuesday, .wednesday, .thursday, .friday]
        return switch self.weekdays {
        case []: String(localized: "Once")
        case Set(Weekday.allCases): String(localized: "Every day")
        case weekdays: String(localized: "Weekdays")
        case [.saturday, .sunday]: String(localized: "Weekends")
        default: Weekday.ordered().filter(self.weekdays.contains).map { $0.shortName() }.formatted(.list(type: .and, width: .narrow))
        }
    }

    /// The days, then what the alarm does.
    var summary: String {
        var parts = [daysDescription]
        if vibrates { parts.append(String(localized: "Vibration")) }
        if thermalWakeMinutes > 0 { parts.append(String(localized: "Thermal wake")) }
        if soundID != nil { parts.append(String(localized: "Sound")) }
        return parts.joined(separator: " · ")
    }

    /// `vibrationIntensity` for a `Slider`.
    var vibrationIntensityValue: Double {
        get { Double(vibrationIntensity) }
        set { vibrationIntensity = Int(newValue.rounded()) }
    }
}
