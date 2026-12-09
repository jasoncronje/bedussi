import SwiftUI

/// A small uppercase label above a value or a group of rows.
struct Caps: View {
    let text: String

    init(_ text: String) {
        self.text = text
    }

    var body: some View {
        Text(text)
            .font(.caption.weight(.bold))
            .tracking(1.2)
            .textCase(.uppercase)
            .foregroundStyle(Theme.dim)
    }
}
