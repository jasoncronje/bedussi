import Foundation

/// `frank` works in levels from -100 to 100. free-sleep maps them to water
/// temperature as °F = 82.5 + level / 100 × 27.5 (55 to 110 °F). Nominal, not measured.
public enum Temperature {
    public static let levelRange = -100...100

    public static func fahrenheit(level: Int) -> Double {
        82.5 + Double(level) / 100 * 27.5
    }

    public static func celsius(level: Int) -> Double {
        (fahrenheit(level: level) - 32) / 1.8
    }

    public static func level(fahrenheit: Double) -> Int {
        Int(((fahrenheit - 82.5) / 27.5 * 100).rounded())
    }

    public static func level(celsius: Double) -> Int {
        level(fahrenheit: celsius * 1.8 + 32)
    }
}
