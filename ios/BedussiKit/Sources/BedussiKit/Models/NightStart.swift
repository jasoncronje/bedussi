import Foundation

/// Starting a night early when the sleeper goes to bed before bedtime
/// (docs/NIGHT-START.md). Hub-wide.
public struct NightStart: Codable, Equatable, Sendable {
    public enum Mode: String, Codable, Sendable {
        /// The hub only logs when a night would have started early.
        case shadow
        /// The night starts then.
        case on
    }

    /// What started a night early.
    public enum Reason: String, Codable, Sendable {
        /// Turned on by hand, then in bed.
        case turnedOn
        /// Ten minutes in bed.
        case inBed
    }

    /// One night that started before its bedtime.
    public struct EarlyStart: Codable, Equatable, Sendable {
        public var profileID: UUID
        /// The scheduled bedtime it replaced.
        public var bedtime: Date
        public var start: Date
        public var reason: Reason

        public init(profileID: UUID, bedtime: Date, start: Date, reason: Reason) {
            self.profileID = profileID
            self.bedtime = bedtime
            self.start = start
            self.reason = reason
        }
    }

    public var mode: Mode
    /// The hub keeps each for 24 hours after its bedtime.
    public var earlyStarts: [EarlyStart]

    public init(mode: Mode = .shadow, earlyStarts: [EarlyStart] = []) {
        self.mode = mode
        self.earlyStarts = earlyStarts
    }

    /// The early start of `profile`'s night running at `now`, if it started early.
    public func earlyStart(of profile: Profile, at now: Date, calendar: Calendar = .current) -> EarlyStart? {
        guard let bedtime = profile.nightStart(at: now, calendar: calendar) else {
            // Before the lead-in the clock sees no night yet, but an early
            // start may already run it.
            guard let next = profile.nextNight(after: now, calendar: calendar) else { return nil }
            return earlyStarts.last {
                $0.profileID == profile.id && $0.start <= now && abs($0.bedtime.timeIntervalSince(next.bedtime)) < 60
            }
        }
        return earlyStarts.last { $0.profileID == profile.id && abs($0.bedtime.timeIntervalSince(bedtime)) < 60 && $0.start <= now }
    }
}

/// What a side's running profile runs now, as the hub works it out.
public struct RunningStage: Codable, Equatable, Sendable {
    public enum Stage: String, Codable, Sendable {
        case bedtime, night, dawn, alarm, nap
    }

    public var stage: Stage
    public var profileID: UUID

    public init(stage: Stage, profileID: UUID) {
        self.stage = stage
        self.profileID = profileID
    }

    /// The night's phase, or nil for an alarm or a nap.
    public var phase: NightPhase? {
        switch stage {
        case .bedtime: .bedtime
        case .night: .night
        case .dawn: .dawn
        case .alarm, .nap: nil
        }
    }
}

extension HubSnapshot {
    /// The phase `profile` runs at `now`. The hub's own stage when it serves
    /// one (it follows sleep and early starts); otherwise the clock's.
    public func phase(of profile: Profile, at now: Date, calendar: Calendar = .current) -> NightPhase? {
        if let stages = runningStages, stages.count == 2 {
            let side: Side = profile.zone == .right ? .right : .left
            let running = stages[side == .left ? 0 : 1]
            guard let running, running.profileID == profile.id else { return nil }
            if running.stage == .alarm {
                return profile.target(at: now, calendar: calendar)?.phase
            }
            return running.phase
        }
        return profile.target(at: now, calendar: calendar)?.phase
    }
}
