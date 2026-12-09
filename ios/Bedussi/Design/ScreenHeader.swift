import SwiftUI

/// The bar at the top of a pushed screen or a sheet.
struct ScreenHeader: View {
    let title: String
    var leading: String?
    var trailing: String?
    var trailingAction: (() -> Void)?

    @Environment(\.dismiss) private var dismiss

    var body: some View {
        ZStack {
            Text(title)
                .font(.headline)
                .foregroundStyle(Theme.ink)
                .accessibilityAddTraits(.isHeader)
            HStack {
                Button {
                    dismiss()
                } label: {
                    Group {
                        if let leading {
                            Text(leading)
                        } else {
                            Image(systemName: "chevron.left")
                                .accessibilityLabel("Back")
                        }
                    }
                    .foregroundStyle(Theme.dim)
                    .frame(minWidth: 44, minHeight: 44, alignment: .leading)
                    .contentShape(.rect)
                }
                Spacer()
                if let trailing, let trailingAction {
                    Button(action: trailingAction) {
                        Text(trailing)
                            .fontWeight(.semibold)
                            .foregroundStyle(Theme.ink)
                            .frame(minWidth: 44, minHeight: 44, alignment: .trailing)
                            .contentShape(.rect)
                    }
                }
            }
            .buttonStyle(.plain)
        }
        .frame(height: 44)
    }
}
