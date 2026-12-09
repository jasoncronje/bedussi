import Foundation

/// How the app shows and steps temperature. The hub only knows levels.
public enum TemperatureUnit: String, Codable, CaseIterable, Sendable, Identifiable {
    /// −10 to +10, one step per ten levels. The default.
    case scale
    case celsius
    case fahrenheit

    public var id: Self { self }

    /// One tap of plus or minus: one point, half a degree Celsius or one degree Fahrenheit.
    public var step: Double {
        self == .celsius ? 0.5 : 1
    }

    public func value(level: Int) -> Double {
        let raw = switch self {
        case .scale: Double(level) / 10
        case .celsius: Temperature.celsius(level: level)
        case .fahrenheit: Temperature.fahrenheit(level: level)
        }
        return (raw / step).rounded() * step
    }

    public func level(value: Double) -> Int {
        switch self {
        case .scale: Int((value * 10).rounded())
        case .celsius: Temperature.level(celsius: value)
        case .fahrenheit: Temperature.level(fahrenheit: value)
        }
    }

    /// The level `steps` taps away from `level`. Stays put if that would leave `limits`.
    public func stepped(level: Int, by steps: Int, limits: TemperatureLimits) -> Int {
        let candidate = self.level(value: value(level: level) + Double(steps) * step)
        return limits.range.contains(candidate) ? candidate : level
    }

    public func formatted(level: Int) -> String {
        let value = value(level: level)
        switch self {
        case .scale:
            let whole = Int(value)
            return whole > 0 ? "+\(whole)" : whole < 0 ? "−\(-whole)" : "0"
        case .celsius:
            return value.formatted(.number.precision(.fractionLength(1))) + "°"
        case .fahrenheit:
            return value.formatted(.number.precision(.fractionLength(0))) + "°"
        }
    }
}
