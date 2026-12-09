import SwiftUI

/// The two tabs, as words on a hairline.
struct TabBar: View {
    @Binding var tab: AppTab

    var body: some View {
        VStack(spacing: 0) {
            Hairline()
            HStack(spacing: 0) {
                ForEach(AppTab.allCases) { item in
                    let isOn = item == tab
                    Button {
                        tab = item
                    } label: {
                        VStack(spacing: 13) {
                            Rectangle()
                                .fill(isOn ? Theme.ink : .clear)
                                .frame(width: 18, height: 2)
                            Text(item.rawValue)
                                .font(.caption2.weight(.semibold))
                                .tracking(1)
                                .textCase(.uppercase)
                                .foregroundStyle(isOn ? Theme.ink : Theme.faint)
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.bottom, 14)
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(isOn ? .isSelected : [])
                }
            }
        }
        .background(Theme.background)
    }
}
