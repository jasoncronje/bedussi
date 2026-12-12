import Foundation

/// Who measured a night.
public enum NightSource: String, Codable, Sendable {
    case bedussi
    /// Imported from Eight Sleep's cloud (`ImportedNight`).
    case eightSleep
}

/// One side's night or nap (PRD 5.7).
public struct NightSummary: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var side: Side
    public var bedIn: Date
    public var bedOut: Date
    public var samples: [VitalSample]
    /// Nil means the hub's own.
    public var source: NightSource?
    /// The night's figures as the source reported them. They win over the
    /// samples' averages: Eight Sleep's nightly HRV is not the mean of its series.
    public var reportedHeartRate: Double?
    public var reportedBreathingRate: Double?
    public var reportedHRV: Double?
    /// Nil means a night: imported nights and older caches have none.
    public var kind: SleepSession.Kind?
    /// The hub session it came from, to edit it. Nil for imported nights.
    public var sessionID: Int64?

    public init(id: String, side: Side, bedIn: Date, bedOut: Date, samples: [VitalSample], source: NightSource? = nil) {
        self.id = id
        self.side = side
        self.bedIn = bedIn
        self.bedOut = bedOut
        self.samples = samples
        self.source = source
    }

    public var isImported: Bool { source == .eightSleep }

    public var isNap: Bool { kind == .nap }

    public var timeInBed: Duration {
        .seconds(bedOut.timeIntervalSince(bedIn))
    }

    public var averageHeartRate: Double? { reportedHeartRate ?? average(\.heartRate) }
    public var averageBreathingRate: Double? { reportedBreathingRate ?? average(\.breathingRate) }
    public var averageHRV: Double? { reportedHRV ?? average(\.hrv) }
    public var averageBedTemperature: Double? { average(\.bedTemperature) }
    /// The share of the measured time spent moving, 0 to 1. Nil when no sample has movement.
    public var averageMovement: Double? {
        let shares = samples.compactMap(\.movement)
        return shares.isEmpty ? nil : shares.reduce(0, +) / Double(shares.count)
    }

    private func average(_ value: KeyPath<VitalSample, Double>) -> Double? {
        guard !samples.isEmpty else { return nil }
        return samples.reduce(0) { $0 + $1[keyPath: value] } / Double(samples.count)
    }
}
