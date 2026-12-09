import BedussiKit
import SwiftUI

/// One thing the bed measures through the night.
enum Metric: String, CaseIterable, Identifiable {
    case heartRate
    case breathingRate
    case hrv
    case bedTemperature

    var id: Self { self }

    var name: String {
        switch self {
        case .heartRate: "Heart rate"
        case .breathingRate: "Breath rate"
        case .hrv: "HRV"
        case .bedTemperature: "Bed temperature"
        }
    }

    var symbol: String {
        switch self {
        case .heartRate: "heart.fill"
        case .breathingRate: "lungs.fill"
        case .hrv: "waveform.path.ecg"
        case .bedTemperature: "thermometer.medium"
        }
    }

    var tint: Color {
        switch self {
        case .heartRate: Theme.heart
        case .breathingRate: Theme.elevation
        case .hrv: Theme.audio
        case .bedTemperature: Theme.warm
        }
    }

    var note: String? {
        self == .hrv ? "Experimental" : nil
    }

    func value(_ sample: VitalSample) -> Double {
        switch self {
        case .heartRate: sample.heartRate
        case .breathingRate: sample.breathingRate
        case .hrv: sample.hrv
        case .bedTemperature: sample.bedTemperature
        }
    }

    func average(_ night: NightSummary) -> Double? {
        switch self {
        case .heartRate: night.averageHeartRate
        case .breathingRate: night.averageBreathingRate
        case .hrv: night.averageHRV
        case .bedTemperature: night.averageBedTemperature
        }
    }

    func text(_ value: Double) -> String {
        switch self {
        case .heartRate: "\(value.formatted(.number.precision(.fractionLength(0)))) bpm"
        case .breathingRate: "\(value.formatted(.number.precision(.fractionLength(1)))) / min"
        case .hrv: "\(value.formatted(.number.precision(.fractionLength(0)))) ms"
        case .bedTemperature: "\(value.formatted(.number.precision(.fractionLength(1))))°C"
        }
    }
}
