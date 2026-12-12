import BedussiKit
import Charts
import SwiftUI

/// One measurement across one night.
struct MetricView: View {
    let metric: Metric
    let night: NightSummary?

    private func chartDomain(for night: NightSummary, average: Double?) -> ClosedRange<Double> {
        var values = night.samples.map(metric.value)
        if let average { values.append(average) }
        guard let low = values.min(), let high = values.max() else { return 0...1 }
        let padding = max((high - low) * 0.15, metric == .heartRate ? 2 : 0.5)
        return (low - padding)...(high + padding)
    }

    var body: some View {
        Screen(title: metric.name, mood: .night) {
            if let night, metric == .movement {
                MovementFigures(night: night)
            } else if let night {
                let average = metric.average(night)
                let domain = chartDomain(for: night, average: average)
                Caps("Average")
                    .padding(.top, 32)
                Text(average.map(metric.text) ?? "–")
                    .font(.numeral(56))
                    .foregroundStyle(Theme.ink)
                    .padding(.bottom, 32)
                Panel {
                Chart {
                    ForEach(night.samples) { sample in
                        AreaMark(
                            x: .value("Time", sample.time),
                            yStart: .value("Baseline", domain.lowerBound),
                            yEnd: .value(metric.name, metric.value(sample))
                        )
                            .foregroundStyle(LinearGradient(colors: [Theme.ink.opacity(0.14), Theme.ink.opacity(0)], startPoint: .top, endPoint: .bottom))
                            .interpolationMethod(.catmullRom)
                            .accessibilityHidden(true)
                        LineMark(x: .value("Time", sample.time), y: .value(metric.name, metric.value(sample)))
                            .foregroundStyle(Theme.ink)
                            .lineStyle(StrokeStyle(lineWidth: 1.5, lineCap: .round))
                            .interpolationMethod(.catmullRom)
                    }
                    if let average {
                        RuleMark(y: .value("Average", average))
                            .foregroundStyle(Theme.dim)
                            .lineStyle(StrokeStyle(lineWidth: 1, dash: [3, 4]))
                    }
                }
                .chartYScale(domain: domain)
                .chartXAxis {
                    AxisMarks(values: .stride(by: .hour, count: 2)) {
                        AxisValueLabel(format: .dateTime.hour())
                            .foregroundStyle(Theme.dim)
                    }
                }
                .chartYAxis {
                    AxisMarks(position: .leading) {
                        AxisValueLabel()
                            .foregroundStyle(Theme.dim)
                    }
                }
                .frame(height: 240)
                .padding(.vertical, 12)
                }
                if let note = metric.note {
                    Text(note)
                        .font(.subheadline)
                        .foregroundStyle(Theme.dim)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.top, 24)
                }
            } else {
                Text("That night is no longer here")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 120)
            }
        }
    }
}
