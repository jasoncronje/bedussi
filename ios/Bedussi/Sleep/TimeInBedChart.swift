import BedussiKit
import Charts
import SwiftUI

struct TimeInBedChart: View {
    let nights: [NightSummary]

    var body: some View {
        Chart(nights) { night in
            BarMark(
                x: .value("Night", night.bedOut, unit: .day),
                y: .value("Hours", night.bedOut.timeIntervalSince(night.bedIn) / 3600)
            )
            .clipShape(.rect(cornerRadius: 4))
        }
        .chartYAxis {
            AxisMarks { value in
                AxisGridLine()
                AxisValueLabel {
                    if let hours = value.as(Double.self) {
                        Text("\(hours.formatted(.number.precision(.fractionLength(0)))) h")
                    }
                }
            }
        }
    }
}
