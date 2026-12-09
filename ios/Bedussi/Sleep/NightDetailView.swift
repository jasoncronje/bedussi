import BedussiKit
import SwiftUI

struct NightDetailView: View {
    let night: NightSummary

    var body: some View {
        List {
            Section {
                NightTiles(night: night)
                    .listRowInsets(EdgeInsets())
                    .listRowBackground(Color.clear)
            } footer: {
                Label("Uncalibrated. These numbers are not checked against a reference device.", systemImage: "exclamationmark.triangle")
            }

            Section("Heart rate") {
                VitalChart(samples: night.samples, value: \.heartRate, unit: "bpm", tint: .red)
            }
            Section("Breathing rate") {
                VitalChart(samples: night.samples, value: \.breathingRate, unit: "/min", tint: .cyan)
            }
            Section {
                VitalChart(samples: night.samples, value: \.hrv, unit: "ms", tint: .purple)
            } header: {
                Text("HRV")
            } footer: {
                Text("Experimental. HRV from bed sensors is noisy.")
            }
            Section("Bed temperature") {
                VitalChart(samples: night.samples, value: \.bedTemperature, unit: "°C", tint: .orange)
            }
        }
        .navigationTitle(Text(night.bedOut, format: .dateTime.weekday(.wide).day().month()))
        .navigationBarTitleDisplayMode(.inline)
    }
}
