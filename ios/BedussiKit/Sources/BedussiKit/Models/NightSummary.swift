import Foundation

/// Who measured a night.
public enum NightSource: String, Codable, Sendable {
    case bedussi
    /// Imported from Eight Sleep's cloud (`ImportedNight`).
    case eightSleep
}

/// One side's night (PRD 5.7).
public struct NightSummary: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var side: Side
    public var bedIn: Date
    public var bedOut: Date
    public var samples: [VitalSample]
    /// Nil means the hub's own.
    public var source: NightSource?

    public init(id: String, side: Side, bedIn: Date, bedOut: Date, samples: [VitalSample], source: NightSource? = nil) {
        self.id = id
        self.side = side
        self.bedIn = bedIn
        self.bedOut = bedOut
        self.samples = samples
        self.source = source
    }

    public var isImported: Bool { source == .eightSleep }

    public var timeInBed: Duration {
        .seconds(bedOut.timeIntervalSince(bedIn))
    }

    public var averageHeartRate: Double? { average(\.heartRate) }
    public var averageBreathingRate: Double? { average(\.breathingRate) }
    public var averageHRV: Double? { average(\.hrv) }
    public var averageBedTemperature: Double? { average(\.bedTemperature) }

    private func average(_ value: KeyPath<VitalSample, Double>) -> Double? {
        guard !samples.isEmpty else { return nil }
        return samples.reduce(0) { $0 + $1[keyPath: value] } / Double(samples.count)
    }
}
