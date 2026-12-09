import BedussiKit
import SwiftUI

/// The headline numbers for one night.
struct NightTiles: View {
    let night: NightSummary

    var body: some View {
        Grid(horizontalSpacing: 12, verticalSpacing: 12) {
            GridRow {
                MetricTile(title: "Time in bed", symbol: "bed.double.fill", tint: .indigo) {
                    Text(night.timeInBed, format: .units(allowed: [.hours, .minutes], width: .narrow))
                }
                MetricTile(title: "In · Out", symbol: "clock.fill", tint: .teal) {
                    Text("\(night.bedIn.formatted(date: .omitted, time: .shortened)) · \(night.bedOut.formatted(date: .omitted, time: .shortened))")
                }
            }
            GridRow {
                MetricTile(title: "Heart rate", symbol: "heart.fill", tint: .red) {
                    Text("\(Text(night.averageHeartRate ?? 0, format: .number.precision(.fractionLength(0)))) \(Text("bpm").font(.subheadline))")
                }
                MetricTile(title: "Breathing", symbol: "lungs.fill", tint: .cyan) {
                    Text("\(Text(night.averageBreathingRate ?? 0, format: .number.precision(.fractionLength(1)))) \(Text("/min").font(.subheadline))")
                }
            }
            GridRow {
                MetricTile(title: "HRV · experimental", symbol: "waveform.path.ecg", tint: .purple) {
                    Text("\(Text(night.averageHRV ?? 0, format: .number.precision(.fractionLength(0)))) \(Text("ms").font(.subheadline))")
                }
                MetricTile(title: "Bed temperature", symbol: "thermometer.medium", tint: .orange) {
                    Text(Measurement(value: night.averageBedTemperature ?? 0, unit: UnitTemperature.celsius), format: .measurement(width: .abbreviated, numberFormatStyle: .number.precision(.fractionLength(1))))
                }
            }
        }
    }
}
