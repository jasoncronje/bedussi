import SwiftUI

extension Color {
    /// Blue for cooling, orange for warming, grey for neutral.
    static func level(_ level: Int) -> Color {
        if level < 0 {
            .blue
        } else if level > 0 {
            .orange
        } else {
            .secondary
        }
    }
}
