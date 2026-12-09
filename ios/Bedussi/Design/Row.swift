import SwiftUI

/// One line of a list: a title, an optional second line, and something on the right.
struct Row<Trailing: View>: View {
    let title: String
    var subtitle: String?
    var icon: String?
    var showsLine = true
    @ViewBuilder var trailing: Trailing

    var body: some View {
        VStack(spacing: 0) {
            if showsLine {
                Hairline()
            }
            HStack(spacing: 12) {
                if let icon {
                    Image(systemName: icon)
                        .foregroundStyle(Theme.dim)
                        .frame(width: 26)
                        .accessibilityHidden(true)
                }
                VStack(alignment: .leading, spacing: 3) {
                    Text(title)
                        .font(.body)
                        .foregroundStyle(Theme.ink)
                    if let subtitle {
                        Text(subtitle)
                            .font(.subheadline)
                            .foregroundStyle(Theme.dim)
                    }
                }
                // Leading even inside a Button label, which centres text.
                .multilineTextAlignment(.leading)
                Spacer(minLength: 12)
                trailing
                    .foregroundStyle(Theme.dim)
            }
            .frame(minHeight: 56)
            .contentShape(.rect)
        }
    }
}

extension Row where Trailing == EmptyView {
    init(title: String, subtitle: String? = nil, icon: String? = nil, showsLine: Bool = true) {
        self.init(title: title, subtitle: subtitle, icon: icon, showsLine: showsLine) {
            EmptyView()
        }
    }
}
