import BedussiKit
import Charts
import SwiftUI

/// The share of the time in bed spent moving, and where in the night it was.
struct MovementFigures: View {
    let night: NightSummary

    var body: some View {
        let share = night.averageMovement
        Caps("Moving")
            .padding(.top, 32)
        Text(share.map(Metric.movement.text) ?? "–")
            .font(.numeral(56))
            .foregroundStyle(Theme.ink)
        Text(share == nil ? " " : "of the time in bed")
            .font(.subheadline)
            .foregroundStyle(Theme.dim)
            .padding(.bottom, 32)
        Panel {
            MovementChart(samples: night.samples)
                .frame(height: 240)
                .padding(.vertical, 12)
        }
        Text(share == nil
            ? "No movement for this night. The hub measures it from version 2026-12-11 on."
            : "Each bar is a few minutes: the taller, the more of them you spent moving.")
            .font(.subheadline)
            .foregroundStyle(Theme.dim)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, 24)
    }
}

/// Movement across a night: one thin bar per few minutes, as tall as the
/// share of that time the sleeper was moving. Still stretches stay empty, so
/// a quiet night reads as a baseline with a few marks on it. Same frame as
/// the other metric charts (values on the leading edge, hours every 2).
struct MovementChart: View {
    let samples: [VitalSample]

    struct Bin: Identifiable {
        let time: Date
        /// Mean share of the bin's time spent moving, 0 to 1.
        let share: Double
        var id: Date { time }
    }

    /// Means over bins long enough that a night fits in about 64 bars.
    static func bins(_ samples: [VitalSample]) -> [Bin] {
        let measured = samples.filter { $0.movement != nil }
        guard let first = measured.first, let last = measured.last else { return [] }
        let span = last.time.timeIntervalSince(first.time)
        let step = [5.0, 10, 15, 20, 30].map { $0 * 60 }.first { span / $0 <= 64 } ?? 1800
        var sums: [Int: (sum: Double, count: Int)] = [:]
        for sample in measured {
            let index = Int(sample.time.timeIntervalSinceReferenceDate / step)
            let old = sums[index] ?? (0, 0)
            sums[index] = (old.sum + (sample.movement ?? 0), old.count + 1)
        }
        return sums.keys.sorted().map { index in
            let bin = sums[index] ?? (0, 1)
            return Bin(time: Date(timeIntervalSinceReferenceDate: (Double(index) + 0.5) * step), share: bin.sum / Double(bin.count))
        }
    }

    /// The top of the value axis: the tallest bar rounded up, never under 10 % so a still night stays low.
    static func top(_ bins: [Bin]) -> Double {
        let peak = bins.map(\.share).max() ?? 0
        return [0.1, 0.2, 0.3, 0.5, 0.75, 1].first { $0 >= peak } ?? 1
    }

    var body: some View {
        let bins = Self.bins(samples)
        let top = Self.top(bins)
        Chart {
            ForEach(bins.filter { $0.share > 0 }) { bin in
                BarMark(x: .value("Time", bin.time), y: .value("Moving", bin.share), width: .fixed(3))
                    .clipShape(.capsule)
                    .foregroundStyle(Theme.ink.opacity(0.35 + 0.65 * min(bin.share / top, 1)))
            }
            RuleMark(y: .value("Still", 0))
                .foregroundStyle(Theme.line)
                .lineStyle(StrokeStyle(lineWidth: 1))
        }
        .chartYScale(domain: 0...top)
        .chartXScale(domain: (samples.first?.time ?? .now)...(samples.last?.time ?? .now))
        .chartXAxis {
            AxisMarks(values: .stride(by: .hour, count: 2)) {
                AxisValueLabel(format: .dateTime.hour())
                    .foregroundStyle(Theme.faint)
            }
        }
        .chartYAxis {
            AxisMarks(position: .leading, values: [0, top / 2, top]) {
                AxisValueLabel(format: FloatingPointFormatStyle<Double>.Percent().precision(.fractionLength(0)))
                    .foregroundStyle(Theme.faint)
            }
        }
        .accessibilityLabel("Movement through the night")
    }
}
