import SwiftUI

/// One line of a list: a title, an optional second line, and something on the right.
struct Row<Trailing: View>: View {
    let title: String
    var subtitle: String?
    var showsLine = true
    @ViewBuilder var trailing: Trailing

    var body: some View {
        VStack(spacing: 0) {
            if showsLine {
                Hairline()
            }
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(title)
                        .font(.body)
                        .foregroundStyle(Theme.ink)
                    if let subtitle {
                        Text(subtitle)
                            .font(.footnote)
                            .foregroundStyle(Theme.dim)
                    }
                }
                Spacer(minLength: 12)
                trailing
                    .foregroundStyle(Theme.dim)
            }
            .padding(.vertical, 15)
            .contentShape(.rect)
        }
    }
}

extension Row where Trailing == EmptyView {
    init(title: String, subtitle: String? = nil, showsLine: Bool = true) {
        self.init(title: title, subtitle: subtitle, showsLine: showsLine) {
            EmptyView()
        }
    }
}
