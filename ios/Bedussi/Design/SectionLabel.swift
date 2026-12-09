import SwiftUI

/// The label that starts a group of rows.
struct SectionLabel: View {
    let text: String

    init(_ text: String) {
        self.text = text
    }

    var body: some View {
        Caps(text)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, 28)
            .padding(.bottom, 10)
            .padding(.leading, 20)
            .accessibilityAddTraits(.isHeader)
    }
}
