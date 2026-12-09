import Foundation

/// One night as Eight Sleep reported it, in the shape the hub stores
/// (`POST /v1/imports/eight-sleep`, `docs/IMPORT.md`). Every figure is Eight
/// Sleep's, not the hub's. Durations are seconds. A night belongs to a
/// profile (an Eight Sleep login is one person); `side` is only where it
/// was slept.
public struct ImportedNight: Codable, Equatable, Sendable, Identifiable {
    public struct Stage: Codable, Equatable, Sendable {
        /// `awake`, `light`, `deep`, `rem` or `out`, as Eight Sleep names them.
        public var stage: String
        public var seconds: Double
    }

    /// A value at a moment. Sent as `[unix ms, value]`.
    public struct Point: Codable, Equatable, Sendable {
        public var time: Date
        public var value: Double

        public init(time: Date, value: Double) {
            self.time = time
            self.value = value
        }

        public init(from decoder: any Decoder) throws {
            var c = try decoder.unkeyedContainer()
            time = Date(timeIntervalSince1970: Double(try c.decode(Int64.self)) / 1000)
            value = try c.decode(Double.self)
        }

        public func encode(to encoder: any Encoder) throws {
            var c = encoder.unkeyedContainer()
            try c.encode(Int64((time.timeIntervalSince1970 * 1000).rounded()))
            try c.encode(value)
        }
    }

    public struct Series: Codable, Equatable, Sendable {
        /// Every 5 minutes, beats per minute.
        public var heartRate: [Point] = []
        /// Every 5 minutes, milliseconds.
        public var hrv: [Point] = []
        /// Hourly, breaths per minute.
        public var breathingRate: [Point] = []
        /// Hourly, °C at the bed surface.
        public var bedTempC: [Point] = []
        /// Hourly, °C.
        public var roomTempC: [Point] = []

        public init() {}

        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            heartRate = try c.decodeIfPresent([Point].self, forKey: .heartRate) ?? []
            hrv = try c.decodeIfPresent([Point].self, forKey: .hrv) ?? []
            breathingRate = try c.decodeIfPresent([Point].self, forKey: .breathingRate) ?? []
            bedTempC = try c.decodeIfPresent([Point].self, forKey: .bedTempC) ?? []
            roomTempC = try c.decodeIfPresent([Point].self, forKey: .roomTempC) ?? []
        }
    }

    /// Eight Sleep's day, `YYYY-MM-DD`.
    public var day: String
    /// The side Eight Sleep says the night was on, if it says.
    public var side: Side?
    public var sessionId: String?
    public var presenceStart: Date
    public var presenceEnd: Date
    public var sleepStart: Date?
    public var sleepEnd: Date?
    public var timeZone: String?
    public var presenceSeconds: Double?
    public var sleepSeconds: Double?
    public var deepSeconds: Double?
    public var remSeconds: Double?
    public var lightSeconds: Double?
    public var awakeSeconds: Double?
    public var wasoSeconds: Double?
    public var score: Double?
    /// The night's figure, beats per minute.
    public var heartRate: Double?
    public var hrv: Double?
    public var breathingRate: Double?
    public var tossAndTurns: Double?
    public var snoreSeconds: Double?
    public var stages: [Stage] = []
    public var series = Series()

    public var id: String { day }

    enum CodingKeys: String, CodingKey {
        case day, side, sessionId, timeZone, presenceSeconds, sleepSeconds, deepSeconds, remSeconds, lightSeconds
        case awakeSeconds, wasoSeconds, score, heartRate, hrv, breathingRate, tossAndTurns, snoreSeconds, stages, series
        case presenceStart = "presenceStartMs"
        case presenceEnd = "presenceEndMs"
        case sleepStart = "sleepStartMs"
        case sleepEnd = "sleepEndMs"
    }

    public init(day: String, side: Side?, presenceStart: Date, presenceEnd: Date) {
        self.day = day
        self.side = side
        self.presenceStart = presenceStart
        self.presenceEnd = presenceEnd
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        day = try c.decode(String.self, forKey: .day)
        side = try c.decodeIfPresent(Side.self, forKey: .side)
        sessionId = try c.decodeIfPresent(String.self, forKey: .sessionId)
        presenceStart = try c.decode(Date.self, forKey: .presenceStart)
        presenceEnd = try c.decode(Date.self, forKey: .presenceEnd)
        sleepStart = try c.decodeIfPresent(Date.self, forKey: .sleepStart)
        sleepEnd = try c.decodeIfPresent(Date.self, forKey: .sleepEnd)
        timeZone = try c.decodeIfPresent(String.self, forKey: .timeZone)
        presenceSeconds = try c.decodeIfPresent(Double.self, forKey: .presenceSeconds)
        sleepSeconds = try c.decodeIfPresent(Double.self, forKey: .sleepSeconds)
        deepSeconds = try c.decodeIfPresent(Double.self, forKey: .deepSeconds)
        remSeconds = try c.decodeIfPresent(Double.self, forKey: .remSeconds)
        lightSeconds = try c.decodeIfPresent(Double.self, forKey: .lightSeconds)
        awakeSeconds = try c.decodeIfPresent(Double.self, forKey: .awakeSeconds)
        wasoSeconds = try c.decodeIfPresent(Double.self, forKey: .wasoSeconds)
        score = try c.decodeIfPresent(Double.self, forKey: .score)
        heartRate = try c.decodeIfPresent(Double.self, forKey: .heartRate)
        hrv = try c.decodeIfPresent(Double.self, forKey: .hrv)
        breathingRate = try c.decodeIfPresent(Double.self, forKey: .breathingRate)
        tossAndTurns = try c.decodeIfPresent(Double.self, forKey: .tossAndTurns)
        snoreSeconds = try c.decodeIfPresent(Double.self, forKey: .snoreSeconds)
        stages = try c.decodeIfPresent([Stage].self, forKey: .stages) ?? []
        series = try c.decodeIfPresent(Series.self, forKey: .series) ?? Series()
    }
}

/// What the hub holds for one profile.
public struct ImportedProfileSummary: Codable, Equatable, Sendable {
    public var nights: Int
    /// Oldest and newest day, `YYYY-MM-DD`.
    public var first: String?
    public var last: String?

    public init(nights: Int = 0, first: String? = nil, last: String? = nil) {
        self.nights = nights
        self.first = first
        self.last = last
    }
}

/// What the hub holds, per profile.
public struct ImportedSummary: Codable, Equatable, Sendable {
    /// Keyed by profile id, lower case.
    public var profiles: [String: ImportedProfileSummary]

    public init(profiles: [String: ImportedProfileSummary] = [:]) {
        self.profiles = profiles
    }

    public subscript(profileID: UUID) -> ImportedProfileSummary {
        profiles[profileID.uuidString.lowercased()] ?? ImportedProfileSummary()
    }

    public var total: Int { profiles.values.reduce(0) { $0 + $1.nights } }
}

extension NightSummary {
    /// An imported night as the Sleep screen shows it: a sample every 5
    /// minutes where Eight Sleep measured heart rate, the other vitals taken
    /// from the nearest reading (or the night's figure when a series is
    /// empty).
    /// `side` is where the profile sleeps now, for the screens that group by side.
    public init(imported night: ImportedNight, side: Side) {
        let s = night.series
        let samples: [VitalSample] = s.heartRate.compactMap { point in
            guard let hrv = nearest(s.hrv, to: point.time, within: 600) ?? night.hrv,
                  let breathing = nearest(s.breathingRate, to: point.time) ?? night.breathingRate,
                  let bed = nearest(s.bedTempC, to: point.time)
            else { return nil }
            return VitalSample(time: point.time, heartRate: point.value, breathingRate: breathing, hrv: hrv, bedTemperature: bed)
        }
        self.init(
            id: "eightsleep-\(night.day)",
            side: side,
            bedIn: night.presenceStart,
            bedOut: night.presenceEnd,
            samples: samples,
            source: .eightSleep
        )
        reportedHeartRate = night.heartRate
        reportedBreathingRate = night.breathingRate
        reportedHRV = night.hrv
    }
}

/// The value nearest `time`, optionally only if within `seconds`.
private func nearest(_ points: [ImportedNight.Point], to time: Date, within seconds: TimeInterval = .infinity) -> Double? {
    guard let best = points.min(by: { abs($0.time.timeIntervalSince(time)) < abs($1.time.timeIntervalSince(time)) }),
          abs(best.time.timeIntervalSince(time)) <= seconds
    else { return nil }
    return best.value
}
