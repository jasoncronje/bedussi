import SwiftUI

/// A thin line with a tick for the value.
struct FlatSlider: View {
    let label: String
    let value: Double
    let range: ClosedRange<Double>
    var tint = Theme.ink
    let change: (Double) -> Void

    private var fraction: Double {
        (min(max(value, range.lowerBound), range.upperBound) - range.lowerBound) / (range.upperBound - range.lowerBound)
    }

    var body: some View {
        GeometryReader { proxy in
            ZStack(alignment: .leading) {
                Capsule()
                    .fill(Theme.line)
                    .frame(height: 4)
                Capsule()
                    .fill(tint)
                    .frame(width: proxy.size.width * fraction, height: 4)
                Circle()
                    .fill(Theme.ink)
                    .frame(width: 18, height: 18)
                    .shadow(color: tint.opacity(0.6), radius: 6)
                    .offset(x: proxy.size.width * fraction - 9)
            }
            .frame(maxHeight: .infinity)
            .contentShape(.rect)
            .gesture(
                DragGesture(minimumDistance: 2)
                    .onChanged { drag in
                        let position = min(max(drag.location.x / proxy.size.width, 0), 1)
                        change((range.lowerBound + position * (range.upperBound - range.lowerBound)).rounded())
                    }
            )
        }
        .frame(height: 44)
        .accessibilityElement()
        .accessibilityLabel(label)
        .accessibilityValue(Text(value, format: .number.precision(.fractionLength(0))))
        .accessibilityAdjustableAction { direction in
            let step = (range.upperBound - range.lowerBound) / 20
            change(min(max(value + (direction == .increment ? step : -step), range.lowerBound), range.upperBound).rounded())
        }
    }
}
