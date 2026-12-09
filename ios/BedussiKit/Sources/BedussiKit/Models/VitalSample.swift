import Foundation

/// One point of a night's vitals. All values are uncalibrated (PRD 5.7).
public struct VitalSample: Codable, Equatable, Sendable, Identifiable {
    public var time: Date
    /// Beats per minute.
    public var heartRate: Double
    /// Breaths per minute.
    public var breathingRate: Double
    /// Milliseconds. Experimental.
    public var hrv: Double
    /// Degrees Celsius at the bed surface.
    public var bedTemperature: Double

    public var id: Date { time }

    public init(time: Date, heartRate: Double, breathingRate: Double, hrv: Double, bedTemperature: Double) {
        self.time = time
        self.heartRate = heartRate
        self.breathingRate = breathingRate
        self.hrv = hrv
        self.bedTemperature = bedTemperature
    }
}
