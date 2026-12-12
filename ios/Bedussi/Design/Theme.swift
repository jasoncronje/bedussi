import SwiftUI

/// The app's colours. Text and surfaces follow light and dark mode; blue is cooling, amber is warming.
enum Theme {
    static let background = Color(.systemBackground)
    static let ink = Color(.label)
    static let dim = Color.primary.opacity(0.76)
    static let faint = Color.primary.opacity(0.52)
    static let line = Color.primary.opacity(0.1)
    static let key = Color.primary.opacity(0.1)
    static let cool = Color(red: 0.27, green: 0.5, blue: 0.88)
    static let warm = Color(red: 0.9, green: 0.3, blue: 0.26)
    static let night = Color(red: 0.4, green: 0.38, blue: 0.78)
    /// Naps on the Sleep screen, beside nights in ink.
    static let nap = Color(red: 0.98, green: 0.76, blue: 0.4)

    /// Blue below zero, amber above, grey at zero.
    static func temperature(_ level: Int) -> Color {
        level < 0 ? cool : level > 0 ? warm : dim
    }
}

extension Font {
    /// Fixed-width digits in one weight: the face for every number that matters.
    static func numeral(_ size: CGFloat, weight: Font.Weight = .medium) -> Font {
        .system(size: size, weight: weight).monospacedDigit()
    }
}
