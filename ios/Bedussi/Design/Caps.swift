import SwiftUI

/// A small uppercase label above a value or a group of rows.
struct Caps: View {
    let text: String

    init(_ text: String) {
        self.text = text
    }

    var body: some View {
        Text(text)
            .font(.caption.weight(.semibold))
            .tracking(1.5)
            .textCase(.uppercase)
            .foregroundStyle(Theme.faint)
    }
}
