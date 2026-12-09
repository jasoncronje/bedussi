import Foundation

/// How the app shows and steps temperature. The hub only knows levels.
public enum TemperatureUnit: String, Codable, CaseIterable, Sendable, Identifiable {
    case celsius
    case fahrenheit

    public var id: Self { self }

    public static var localeDefault: TemperatureUnit {
        Locale.current.measurementSystem == .us ? .fahrenheit : .celsius
    }

    /// One tap of plus or minus: half a degree Celsius or one degree Fahrenheit.
    public var step: Double {
        self == .celsius ? 0.5 : 1
    }

    public func degrees(level: Int) -> Double {
        let raw = self == .celsius ? Temperature.celsius(level: level) : Temperature.fahrenheit(level: level)
        return (raw / step).rounded() * step
    }

    public func level(degrees: Double) -> Int {
        self == .celsius ? Temperature.level(celsius: degrees) : Temperature.level(fahrenheit: degrees)
    }

    /// The level for the nearest whole step, kept inside `limits`.
    public func snapped(level: Int, limits: TemperatureLimits) -> Int {
        limits.clamped(self.level(degrees: degrees(level: level)))
    }

    /// The level `steps` taps away from `level`. Stays put if that would leave `limits`.
    public func stepped(level: Int, by steps: Int, limits: TemperatureLimits) -> Int {
        let candidate = self.level(degrees: degrees(level: level) + Double(steps) * step)
        return limits.range.contains(candidate) ? candidate : level
    }

    public func formatted(level: Int) -> String {
        degrees(level: level).formatted(.number.precision(.fractionLength(self == .celsius ? 1 : 0))) + "°"
    }
}
