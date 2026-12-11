import Foundation

/// A profile's temperature for the night: three levels and when each starts.
/// Night and Dawn start by the clock, or with `followSleep` when the sleeper falls asleep.
public struct NightPlan: Codable, Equatable, Sendable {
    public var bedtime: TimeOfDay
    public var bedtimeLevel: Int
    public var nightLevel: Int
    public var dawnLevel: Int
    /// The side turns on this long before bedtime, so the bed is ready.
    public var leadMinutes: Int
    /// Night starts this long after bedtime.
    public var nightAfterMinutes: Int
    /// Dawn starts this long after Night.
    public var dawnAfterMinutes: Int
    /// The side turns off this long after the morning's alarm.
    public var offAfterAlarmMinutes: Int
    /// How long the night runs when no alarm ends it.
    public var fallbackMinutes: Int
    /// Night starts when the sleeper falls asleep, and Dawn `dawnAfterMinutes` after that.
    /// The hub needs its sleep helper for this; without a verdict it falls back to the clock.
    public var followSleep: Bool

    public init(
        bedtime: TimeOfDay = TimeOfDay(hour: 22),
        bedtimeLevel: Int = 0,
        nightLevel: Int = -20,
        dawnLevel: Int = 0,
        leadMinutes: Int = 30,
        nightAfterMinutes: Int = 60,
        dawnAfterMinutes: Int = 240,
        offAfterAlarmMinutes: Int = 30,
        fallbackMinutes: Int = 600,
        followSleep: Bool = false
    ) {
        self.bedtime = bedtime
        self.bedtimeLevel = bedtimeLevel
        self.nightLevel = nightLevel
        self.dawnLevel = dawnLevel
        self.leadMinutes = leadMinutes
        self.nightAfterMinutes = nightAfterMinutes
        self.dawnAfterMinutes = dawnAfterMinutes
        self.offAfterAlarmMinutes = offAfterAlarmMinutes
        self.fallbackMinutes = fallbackMinutes
        self.followSleep = followSleep
    }

    /// A hub from before follow sleep, and a hub with it off, leave `followSleep` out.
    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        bedtime = try c.decode(TimeOfDay.self, forKey: .bedtime)
        bedtimeLevel = try c.decode(Int.self, forKey: .bedtimeLevel)
        nightLevel = try c.decode(Int.self, forKey: .nightLevel)
        dawnLevel = try c.decode(Int.self, forKey: .dawnLevel)
        leadMinutes = try c.decode(Int.self, forKey: .leadMinutes)
        nightAfterMinutes = try c.decode(Int.self, forKey: .nightAfterMinutes)
        dawnAfterMinutes = try c.decode(Int.self, forKey: .dawnAfterMinutes)
        offAfterAlarmMinutes = try c.decode(Int.self, forKey: .offAfterAlarmMinutes)
        fallbackMinutes = try c.decode(Int.self, forKey: .fallbackMinutes)
        followSleep = try c.decodeIfPresent(Bool.self, forKey: .followSleep) ?? false
    }

    public subscript(phase: NightPhase) -> Int {
        get {
            switch phase {
            case .bedtime: bedtimeLevel
            case .night: nightLevel
            case .dawn: dawnLevel
            }
        }
        set {
            switch phase {
            case .bedtime: bedtimeLevel = newValue
            case .night: nightLevel = newValue
            case .dawn: dawnLevel = newValue
            }
        }
    }

    /// The phase `minutes` after bedtime. Negative minutes are the lead-in.
    public func phase(minutesAfterBedtime minutes: Int) -> NightPhase {
        if minutes < nightAfterMinutes { return .bedtime }
        return minutes < nightAfterMinutes + dawnAfterMinutes ? .night : .dawn
    }
}
