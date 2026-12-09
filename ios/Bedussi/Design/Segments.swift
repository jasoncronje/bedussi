import SwiftUI

/// A row of words; the chosen one is white and underlined.
struct Segments<Value: Hashable>: View {
    let options: [(value: Value, name: String)]
    let selection: Value?
    var font: Font = .body
    let select: (Value) -> Void

    var body: some View {
        HStack(spacing: 0) {
            ForEach(options, id: \.value) { option in
                let isOn = option.value == selection
                Button {
                    select(option.value)
                } label: {
                    Text(option.name)
                        .font(font.weight(isOn ? .medium : .regular))
                        .foregroundStyle(isOn ? Theme.ink : Theme.faint)
                        .padding(.vertical, 8)
                        .overlay(alignment: .bottom) {
                            Rectangle()
                                .fill(isOn ? Theme.ink : .clear)
                                .frame(height: 2)
                        }
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(isOn ? .isSelected : [])
                if option.value != options.last?.value {
                    Spacer(minLength: 8)
                }
            }
        }
    }
}
