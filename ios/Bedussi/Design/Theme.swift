import SwiftUI

/// The app's colours. Blue is cooling and the one accent; amber is warming. Everything else is white or grey on black.
enum Theme {
    static let background = Color.black
    static let ink = Color(white: 0.96)
    static let dim = Color(white: 0.6)
    static let faint = Color(white: 0.36)
    static let line = Color.white.opacity(0.12)
    static let cool = Color(red: 0.36, green: 0.68, blue: 0.98)
    static let warm = Color(red: 0.98, green: 0.62, blue: 0.3)

    /// Blue below zero, amber above, grey at zero.
    static func temperature(_ level: Int) -> Color {
        level < 0 ? cool : level > 0 ? warm : dim
    }
}

extension Font {
    /// Light, condensed, fixed-width digits: the face for every number that matters.
    static func numeral(_ size: CGFloat) -> Font {
        .system(size: size, weight: .light).width(.condensed).monospacedDigit()
    }
}
