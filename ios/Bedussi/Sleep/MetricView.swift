import BedussiKit
import Charts
import SwiftUI

/// One measurement across one night.
struct MetricView: View {
    let metric: Metric
    let night: NightSummary?

    var body: some View {
        Screen {
            ScreenHeader(title: metric.name)
            if let night {
                Label("Average", systemImage: metric.symbol)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(metric.tint)
                    .padding(.top, 20)
                Text(metric.average(night).map(metric.text) ?? "–")
                    .font(.system(size: 56, weight: .thin, design: .rounded))
                    .monospacedDigit()
                    .foregroundStyle(Theme.ink)
                    .padding(.bottom, 28)
                Chart(night.samples) { sample in
                    LineMark(x: .value("Time", sample.time), y: .value(metric.name, metric.value(sample)))
                        .foregroundStyle(metric.tint)
                        .lineStyle(StrokeStyle(lineWidth: 2.5, lineCap: .round))
                        .interpolationMethod(.catmullRom)
                }
                .chartYScale(domain: .automatic(includesZero: false))
                .chartXAxis {
                    AxisMarks(values: .stride(by: .hour, count: 2)) {
                        AxisValueLabel(format: .dateTime.hour())
                            .foregroundStyle(Theme.faint)
                    }
                }
                .chartYAxis {
                    AxisMarks(position: .leading) {
                        AxisGridLine()
                            .foregroundStyle(Theme.line)
                        AxisValueLabel()
                            .foregroundStyle(Theme.faint)
                    }
                }
                .frame(height: 240)
                if let note = metric.note {
                    Text(note)
                        .font(.footnote)
                        .foregroundStyle(Theme.faint)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.top, 20)
                }
            } else {
                Text("That night is no longer here.")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 80)
            }
        }
    }
}
