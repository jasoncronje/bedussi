import Foundation

/// One night or nap as the hub keeps it (`docs/SESSIONS.md`, `docs/API.md`
/// Sessions and metrics): in-bed stretches joined by exits. Uncalibrated.
public struct SleepSession: Codable, Equatable, Sendable, Identifiable {
    public enum Kind: String, Codable, Sendable {
        case night, nap
    }

    /// Whose presence made it: one side, or the bed with one sleeper across both.
    public enum Who: String, Codable, Sendable {
        case left, right, bed

        public init(_ side: Side) {
            self = side == .left ? .left : .right
        }

        /// Whether a profile on `zone` should see this session: its own side
        /// and the whole bed's; a profile on both sides sees them all.
        public func belongs(to zone: Zone) -> Bool {
            switch (self, zone) {
            case (.bed, _), (_, .both), (.left, .left), (.right, .right): true
            default: false
            }
        }
    }

    /// The kind and times from before the first hand edit.
    public struct Original: Codable, Equatable, Sendable {
        public var kind: Kind
        public var bedIn: Date
        public var bedOut: Date

        public init(kind: Kind, bedIn: Date, bedOut: Date) {
            self.kind = kind
            self.bedIn = bedIn
            self.bedOut = bedOut
        }

        enum CodingKeys: String, CodingKey {
            case kind
            case bedIn = "inMs"
            case bedOut = "outMs"
        }
    }

    /// One measure over the in-bed stretches.
    public struct Measure: Codable, Equatable, Sendable {
        public var avg: Double
        /// The 10th and 90th percentiles.
        public var low: Double
        public var high: Double
        /// The share of in-bed windows that had a value, 0 to 1.
        public var coverage: Double
    }

    public struct Summary: Codable, Equatable, Sendable {
        public var hr: Measure?
        public var br: Measure?
        public var hrv: Measure?
        /// Degrees Celsius.
        public var bedTemp: Measure?
        public var windows: Int?
    }

    public var id: Int64
    public var who: Who
    public var kind: Kind
    /// The wake date in the bed's time zone, `YYYY-MM-DD`.
    public var date: String
    public var bedIn: Date
    public var bedOut: Date
    /// The sum of the stretches, in milliseconds. Exits and data gaps don't count.
    public var inBedMs: Int64
    public var exits: Int
    public var exitMs: Int64
    public var unknownMs: Int64
    public var dataGap: Bool
    /// The in-bed periods, each `[from, to]`. Empty on sessions from before they were kept.
    public var stretches: [[Date]]
    public var summary: Summary?
    /// `hub` for the hub's own, `free-sleep` for nights brought over from free-sleep.
    public var source: String
    /// Someone changed its kind or times by hand.
    public var edited: Bool
    /// Deleted by hand. The hub keeps the row, so it can come back.
    public var deleted: Bool
    public var original: Original?

    public init(
        id: Int64, who: Who, kind: Kind, date: String, bedIn: Date, bedOut: Date, inBedMs: Int64,
        exits: Int = 0, exitMs: Int64 = 0, unknownMs: Int64 = 0, dataGap: Bool = false,
        stretches: [[Date]] = [], summary: Summary? = nil, source: String = "hub",
        edited: Bool = false, deleted: Bool = false, original: Original? = nil
    ) {
        self.id = id
        self.who = who
        self.kind = kind
        self.date = date
        self.bedIn = bedIn
        self.bedOut = bedOut
        self.inBedMs = inBedMs
        self.exits = exits
        self.exitMs = exitMs
        self.unknownMs = unknownMs
        self.dataGap = dataGap
        self.stretches = stretches
        self.summary = summary
        self.source = source
        self.edited = edited
        self.deleted = deleted
        self.original = original
    }

    public var isImported: Bool { source != "hub" }

    public var minutesInBed: Int { Int(inBedMs / 60_000) }

    enum CodingKeys: String, CodingKey {
        case id, who, kind, date, inBedMs, exits, exitMs, unknownMs, dataGap, stretches, summary, source, edited, deleted, original
        case bedIn = "inMs"
        case bedOut = "outMs"
    }

    /// Everything past the times can be missing: hubs before hand edits sent
    /// no `edited`, `deleted` or `original`.
    public init(from decoder: any Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        id = try values.decode(Int64.self, forKey: .id)
        who = try values.decode(Who.self, forKey: .who)
        kind = try values.decode(Kind.self, forKey: .kind)
        date = try values.decodeIfPresent(String.self, forKey: .date) ?? ""
        bedIn = try values.decode(Date.self, forKey: .bedIn)
        bedOut = try values.decode(Date.self, forKey: .bedOut)
        inBedMs = try values.decode(Int64.self, forKey: .inBedMs)
        exits = try values.decodeIfPresent(Int.self, forKey: .exits) ?? 0
        exitMs = try values.decodeIfPresent(Int64.self, forKey: .exitMs) ?? 0
        unknownMs = try values.decodeIfPresent(Int64.self, forKey: .unknownMs) ?? 0
        dataGap = try values.decodeIfPresent(Bool.self, forKey: .dataGap) ?? false
        stretches = try values.decodeIfPresent([[Date]].self, forKey: .stretches) ?? []
        summary = try values.decodeIfPresent(Summary.self, forKey: .summary)
        source = try values.decodeIfPresent(String.self, forKey: .source) ?? "hub"
        edited = try values.decodeIfPresent(Bool.self, forKey: .edited) ?? false
        deleted = try values.decodeIfPresent(Bool.self, forKey: .deleted) ?? false
        original = try values.decodeIfPresent(Original.self, forKey: .original)
    }
}

/// A hand edit of a session (`PATCH /v1/sessions/<id>`): only what is set changes.
public struct SessionEdit: Encodable, Equatable, Sendable {
    public var kind: SleepSession.Kind?
    public var bedIn: Date?
    public var bedOut: Date?
    /// False brings a deleted session back; true deletes it.
    public var deleted: Bool?

    public init(kind: SleepSession.Kind? = nil, bedIn: Date? = nil, bedOut: Date? = nil, deleted: Bool? = nil) {
        self.kind = kind
        self.bedIn = bedIn
        self.bedOut = bedOut
        self.deleted = deleted
    }

    enum CodingKeys: String, CodingKey {
        case kind, deleted
        case bedIn = "inMs"
        case bedOut = "outMs"
    }

    /// Times go as whole milliseconds: the hub takes no fractions.
    public func encode(to encoder: any Encoder) throws {
        var values = encoder.container(keyedBy: CodingKeys.self)
        try values.encodeIfPresent(kind, forKey: .kind)
        try values.encodeIfPresent(bedIn.map(Self.milliseconds), forKey: .bedIn)
        try values.encodeIfPresent(bedOut.map(Self.milliseconds), forKey: .bedOut)
        try values.encodeIfPresent(deleted, forKey: .deleted)
    }

    static func milliseconds(_ date: Date) -> Int64 {
        Int64((date.timeIntervalSince1970 * 1000).rounded())
    }
}
