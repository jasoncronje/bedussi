import SwiftUI

/// A row that opens in place to a short list of choices, drawn in the app's
/// own look rather than a system menu.
struct Dropdown<Value: Hashable>: View {
    let title: String
    @Binding var selection: Value
    let options: [(value: Value, name: String)]
    var showsLine = true

    @State private var isOpen = false

    var body: some View {
        VStack(spacing: 0) {
            Button {
                withAnimation(.snappy(duration: 0.25)) { isOpen.toggle() }
            } label: {
                Row(title: title, showsLine: showsLine) {
                    HStack(spacing: 8) {
                        Text(name(of: selection))
                        Image(systemName: "chevron.down")
                            .font(.footnote.weight(.semibold))
                            .foregroundStyle(Theme.faint)
                            .rotationEffect(.degrees(isOpen ? 180 : 0))
                            .accessibilityHidden(true)
                    }
                }
            }
            .buttonStyle(.plain)
            .accessibilityValue(name(of: selection))
            .accessibilityHint(isOpen ? "Closes the choices" : "Shows the choices")

            if isOpen {
                VStack(spacing: 0) {
                    ForEach(Array(options.enumerated()), id: \.offset) { index, option in
                        if index > 0 {
                            Hairline()
                        }
                        Button {
                            selection = option.value
                            withAnimation(.snappy(duration: 0.25)) { isOpen = false }
                        } label: {
                            HStack {
                                Text(option.name)
                                    .foregroundStyle(option.value == selection ? Theme.ink : Theme.dim)
                                Spacer()
                                if option.value == selection {
                                    Image(systemName: "checkmark")
                                        .font(.body.weight(.semibold))
                                        .foregroundStyle(Theme.cool)
                                }
                            }
                            .frame(minHeight: 48)
                            .padding(.horizontal, 14)
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(option.value == selection ? .isSelected : [])
                    }
                }
                .background(Theme.key, in: .rect(cornerRadius: 10))
                .padding(.bottom, 12)
                .transition(.opacity.combined(with: .move(edge: .top)))
            }
        }
        .sensoryFeedback(.selection, trigger: selection)
    }

    private func name(of value: Value) -> String {
        options.first { $0.value == value }?.name ?? ""
    }
}
