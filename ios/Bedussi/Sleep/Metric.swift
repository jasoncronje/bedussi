import BedussiKit
import SwiftUI

/// One thing the bed measures through the night.
enum Metric: String, CaseIterable, Identifiable {
    case heartRate
    case breathingRate
    case hrv
    case movement
    case bedTemperature

    var id: Self { self }

    var name: String {
        switch self {
        case .heartRate: "Heart rate"
        case .breathingRate: "Breath rate"
        case .hrv: "HRV"
        case .movement: "Movement"
        case .bedTemperature: "Bed temperature"
        }
    }

    var symbol: String {
        switch self {
        case .heartRate: "heart"
        case .breathingRate: "lungs"
        case .hrv: "waveform.path.ecg"
        case .movement: "arrow.left.and.right"
        case .bedTemperature: "thermometer.medium"
        }
    }

    var note: String? {
        self == .hrv ? "Experimental" : nil
    }

    /// Movement is a share of time, 0 to 1 (0 where it wasn't measured; `MovementChart` skips those).
    func value(_ sample: VitalSample) -> Double {
        switch self {
        case .heartRate: sample.heartRate
        case .breathingRate: sample.breathingRate
        case .hrv: sample.hrv
        case .movement: sample.movement ?? 0
        case .bedTemperature: sample.bedTemperature
        }
    }

    func average(_ night: NightSummary) -> Double? {
        switch self {
        case .heartRate: night.averageHeartRate
        case .breathingRate: night.averageBreathingRate
        case .hrv: night.averageHRV
        case .movement: night.averageMovement
        case .bedTemperature: night.averageBedTemperature
        }
    }

    func text(_ value: Double) -> String {
        switch self {
        case .heartRate: "\(value.formatted(.number.precision(.fractionLength(0)))) bpm"
        case .breathingRate: "\(value.formatted(.number.precision(.fractionLength(1)))) / min"
        case .hrv: "\(value.formatted(.number.precision(.fractionLength(0)))) ms"
        // One decimal under 10 %, so a still night doesn't read 0.
        case .movement: value.formatted(.percent.precision(.fractionLength(value > 0 && value < 0.0995 ? 1 : 0)))
        case .bedTemperature: "\(value.formatted(.number.precision(.fractionLength(1))))°C"
        }
    }
}
