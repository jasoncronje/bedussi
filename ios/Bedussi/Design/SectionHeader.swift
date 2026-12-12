import SwiftUI

/// The first line of a section on Bed: its name, and a chevron into its own screen.
struct SectionHeader: View {
    let title: String
    let route: Route
    /// Shown before the chevron, e.g. "Offline".
    var status: String?

    private var symbol: String {
        switch route {
        case .temperature: "moon"
        case .alarms: "alarm"
        case .elevation: "bed.double"
        case .audio: "waveform"
        default: "person.2"
        }
    }

    var body: some View {
        NavigationLink(value: route) {
            SectionHeaderLabel(title: title, symbol: symbol) {
                if let status {
                    Text(status)
                        .font(.footnote)
                        .foregroundStyle(Theme.dim)
                }
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(status.map { "\(title), \($0)" } ?? title)
        .accessibilityAddTraits(.isHeader)
    }
}

struct SectionHeaderLabel<Trailing: View>: View {
    let title: String
    let symbol: String
    var showsChevron = true
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: symbol)
                .font(.callout.weight(.medium))
                .foregroundStyle(Theme.dim)
                .frame(width: 19)
                .accessibilityHidden(true)
            Text(title)
                .font(.callout.weight(.semibold))
                .foregroundStyle(Theme.ink)
            Spacer()
            trailing
            if showsChevron {
                Image(systemName: "chevron.right")
                    .font(.caption.weight(.medium))
                    .foregroundStyle(Theme.faint)
            }
        }
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
        .contentShape(.rect)
    }
}
