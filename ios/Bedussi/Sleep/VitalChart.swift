import BedussiKit
import Charts
import SwiftUI

/// One vital over the night.
struct VitalChart: View {
    let samples: [VitalSample]
    let value: KeyPath<VitalSample, Double>
    let unit: String
    let tint: Color

    var body: some View {
        Chart(samples) { sample in
            LineMark(x: .value("Time", sample.time), y: .value(unit, sample[keyPath: value]))
                .interpolationMethod(.catmullRom)
        }
        .foregroundStyle(tint)
        .chartYScale(domain: .automatic(includesZero: false))
        .chartXAxis {
            AxisMarks(values: .stride(by: .hour, count: 2)) {
                AxisGridLine()
                AxisValueLabel(format: .dateTime.hour())
            }
        }
        .frame(height: 140)
    }
}
