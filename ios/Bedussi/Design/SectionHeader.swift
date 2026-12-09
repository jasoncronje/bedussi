import SwiftUI

/// The first line of a section on Bed: its name, and a chevron into its own screen.
struct SectionHeader: View {
    let title: String
    let route: Route

    var body: some View {
        NavigationLink(value: route) {
            HStack {
                Caps(title)
                Spacer()
                Image(systemName: "chevron.right")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(Theme.faint)
            }
            .frame(minHeight: 48)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityAddTraits(.isHeader)
    }
}
