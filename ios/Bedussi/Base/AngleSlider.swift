import SwiftUI

struct AngleSlider: View {
    let title: LocalizedStringKey
    @Binding var value: Double
    let limit: Double
    let onEditingChanged: (Bool) -> Void

    var body: some View {
        VStack(alignment: .leading) {
            LabeledContent(title) {
                Text("\(value.formatted(.number.precision(.fractionLength(0))))°")
                    .monospacedDigit()
            }
            Slider(value: $value, in: 0...limit, step: 1, onEditingChanged: onEditingChanged) {
                Text(title)
            }
        }
    }
}
