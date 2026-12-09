import SwiftUI

/// The app's few colours. White is for what is on; blue and amber are only for temperature.
enum Theme {
    static let background = Color(red: 0.02, green: 0.024, blue: 0.04)
    static let panel = Color(red: 0.09, green: 0.1, blue: 0.13)
    static let line = Color.white.opacity(0.1)
    static let edge = Color.white.opacity(0.28)
    static let ink = Color(white: 0.97)
    static let dim = Color(red: 0.64, green: 0.67, blue: 0.73)
    static let faint = Color(red: 0.43, green: 0.46, blue: 0.52)
    static let cool = Color(red: 0.36, green: 0.72, blue: 0.96)
    static let warm = Color(red: 0.96, green: 0.72, blue: 0.36)
    static let alarm = Color(red: 1, green: 0.8, blue: 0.3)
    static let elevation = Color(red: 0.4, green: 0.9, blue: 0.74)
    static let audio = Color(red: 1, green: 0.45, blue: 0.66)
    static let nap = Color(red: 0.58, green: 0.62, blue: 1)
    static let heart = Color(red: 1, green: 0.4, blue: 0.43)
    static let corner: CGFloat = 10
}
