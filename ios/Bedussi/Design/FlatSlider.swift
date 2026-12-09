import SwiftUI

/// A thin line with a tick for the value.
struct FlatSlider: View {
    let label: String
    let value: Double
    let range: ClosedRange<Double>
    let change: (Double) -> Void

    private var fraction: Double {
        (min(max(value, range.lowerBound), range.upperBound) - range.lowerBound) / (range.upperBound - range.lowerBound)
    }

    var body: some View {
        GeometryReader { proxy in
            ZStack(alignment: .leading) {
                Rectangle()
                    .fill(Theme.edge)
                    .frame(height: 2)
                Rectangle()
                    .fill(Theme.ink)
                    .frame(width: proxy.size.width * fraction, height: 2)
                Rectangle()
                    .fill(Theme.ink)
                    .frame(width: 2, height: 16)
                    .offset(x: proxy.size.width * fraction - 1)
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
