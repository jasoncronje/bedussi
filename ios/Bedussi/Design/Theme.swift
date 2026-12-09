import SwiftUI

/// The app's colours. Text and surfaces follow light and dark mode; blue is cooling, amber is warming.
enum Theme {
    static let background = Color(.systemBackground)
    static let ink = Color(.label)
    static let dim = Color.secondary
    static let faint = Color.primary.opacity(0.3)
    static let line = Color.primary.opacity(0.1)
    static let key = Color.primary.opacity(0.1)
    static let cool = Color(red: 0.22, green: 0.56, blue: 0.98)
    static let warm = Color(red: 0.98, green: 0.52, blue: 0.2)
    static let night = Color(red: 0.42, green: 0.4, blue: 0.95)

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
