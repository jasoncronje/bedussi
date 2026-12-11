import Foundation

/// `frank` works in levels from -100 to 100. This is the hub's conversion to
/// water temperature (`crates/bedussi-hub/src/level.rs`), kept identical so
/// the app and the hub show the same degrees for a level.
///
/// Provisional calibration, measured on a Pod 4 on 2026-12-08: level 0 is
/// 27.0 °C, +50 is 36.2 °C and −50 is 21.0 °C. The scale is not symmetric, so
/// warm and cool levels have their own slope (0.184 and 0.12 °C per level).
/// Levels beyond ±50 are extrapolated: −100 is 15.0 °C, +100 is 45.4 °C.
public enum Temperature {
    public static let levelRange = -100...100

    static let zeroCelsius = 27.0
    static let warmCelsiusPerLevel = (36.2 - zeroCelsius) / 50
    static let coolCelsiusPerLevel = (zeroCelsius - 21.0) / 50

    /// Water temperature in °C. Levels outside −100 to 100 count as the nearest end.
    public static func celsius(level: Int) -> Double {
        let level = Double(min(max(level, levelRange.lowerBound), levelRange.upperBound))
        return zeroCelsius + level * (level >= 0 ? warmCelsiusPerLevel : coolCelsiusPerLevel)
    }

    public static func fahrenheit(level: Int) -> Double {
        celsius(level: level) * 1.8 + 32
    }

    /// The level, −100 to 100, closest to a water temperature in °C.
    public static func level(celsius: Double) -> Int {
        let delta = celsius - zeroCelsius
        let level = delta / (delta >= 0 ? warmCelsiusPerLevel : coolCelsiusPerLevel)
        guard level.isFinite else { return 0 }
        return Int(min(max(level.rounded(), -100), 100))
    }

    public static func level(fahrenheit: Double) -> Int {
        level(celsius: (fahrenheit - 32) / 1.8)
    }
}
