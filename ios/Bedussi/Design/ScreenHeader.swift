import SwiftUI

/// The top of a screen. Pushed screens use the system navigation bar;
/// sheets, which have no bar, draw Cancel and Done themselves.
struct ScreenHeader: View {
    let title: String
    var leading: String?
    var trailing: String?
    var trailingSymbol: String?
    var trailingAction: (() -> Void)?

    @Environment(\.dismiss) private var dismiss

    var body: some View {
        if let leading {
            ZStack {
                Text(title)
                    .font(.headline)
                    .foregroundStyle(Theme.ink)
                    .accessibilityAddTraits(.isHeader)
                HStack {
                    Button(leading) {
                        dismiss()
                    }
                    .foregroundStyle(Theme.dim)
                    Spacer()
                    if let trailing, let trailingAction {
                        Button(trailing, action: trailingAction)
                            .fontWeight(.semibold)
                            .foregroundStyle(Theme.ink)
                    }
                }
                .buttonStyle(.plain)
            }
            .frame(height: 44)
        } else {
            Color.clear
                .frame(height: 8)
                .navigationTitle(title)
                .navigationBarTitleDisplayMode(.inline)
                .toolbarVisibility(.hidden, for: .tabBar)
                .toolbar {
                    if let trailing, let trailingAction {
                        ToolbarItem(placement: .topBarTrailing) {
                            if let trailingSymbol {
                                Button(trailing, systemImage: trailingSymbol, action: trailingAction)
                            } else {
                                Button(trailing, action: trailingAction)
                            }
                        }
                    }
                }
        }
    }
}
