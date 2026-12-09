import SwiftUI

/// A line one device pixel thick.
struct Hairline: View {
    @Environment(\.displayScale) private var displayScale

    var body: some View {
        Rectangle()
            .fill(Theme.line)
            .frame(height: 1 / displayScale)
    }
}
