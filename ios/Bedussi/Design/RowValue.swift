import SwiftUI

/// The right side of a row that opens something: a value and a chevron.
struct RowValue: View {
    var text: String?

    init(_ text: String? = nil) {
        self.text = text
    }

    var body: some View {
        HStack(spacing: 8) {
            if let text {
                Text(text)
                    .monospacedDigit()
            }
            Image(systemName: "chevron.right")
                .font(.footnote.weight(.semibold))
                .foregroundStyle(Theme.faint)
                .accessibilityHidden(true)
        }
    }
}
