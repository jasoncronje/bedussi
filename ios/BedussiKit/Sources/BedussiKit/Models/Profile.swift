import Foundation

/// One sleeper: a name, where they sleep, and everything the bed does for them.
public struct Profile: Codable, Equatable, Sendable, Identifiable {
    public var id: UUID
    /// The hub revision of the snapshot this edit started from.
    public var revision: String?
    public var name: String
    /// Left, right, or the whole bed.
    public var zone: Zone
    /// Off: the bed does nothing for this profile until it is turned back on.
    /// At most one active profile per side (`ProfileConflict`).
    public var isPaused: Bool
    /// Pauses temperature, alarms and audio while the sleeper is away.
    public var isAway: Bool
    public var night: NightPlan
    public var alarms: [Alarm]
    public var base: BaseAutomation
    public var audio: AudioAutomation
    /// A nap in progress ends here, with an alarm.
    public var napEndsAt: Date?
    /// What tap gestures do on this profile's side while it has the side.
    /// Nil from a hub older than per-profile taps; saving it then keeps
    /// what the hub has.
    public var taps: SideTaps?
    /// Bedtime routines (`BedtimeRoutine`). Nil from a hub older than
    /// routines; saving it then keeps what the hub has.
    public var routines: [BedtimeRoutine]?

    public init(
        id: UUID = UUID(),
        name: String,
        zone: Zone,
        isPaused: Bool = false,
        isAway: Bool = false,
        night: NightPlan = NightPlan(),
        alarms: [Alarm] = [],
        base: BaseAutomation = BaseAutomation(),
        audio: AudioAutomation = AudioAutomation(),
        napEndsAt: Date? = nil,
        taps: SideTaps? = SideTaps(),
        routines: [BedtimeRoutine]? = [],
        revision: String? = nil
    ) {
        self.id = id
        self.revision = revision
        self.name = name
        self.zone = zone
        self.isPaused = isPaused
        self.isAway = isAway
        self.night = night
        self.alarms = alarms
        self.base = base
        self.audio = audio
        self.napEndsAt = napEndsAt
        self.taps = taps
        self.routines = routines
    }

    /// The bed acts for this profile only while it has its side and is not away.
    public var isRunning: Bool { !isPaused && !isAway }

    /// The next time any of this profile's alarms rings.
    public func nextAlarm(after date: Date, calendar: Calendar = .current) -> (alarm: Alarm, date: Date)? {
        alarms
            .compactMap { alarm in alarm.nextFireDate(after: date, calendar: calendar).map { (alarm, $0) } }
            .min { $0.1 < $1.1 }
    }

    /// The night running at `now`, or nil when none is. A night runs from
    /// the lead-in before bedtime until a while after the morning's alarm.
    /// When two overlap the later one runs.
    public func runningNight(at now: Date, calendar: Calendar = .current) -> ScheduledNight? {
        var running: ScheduledNight?
        for night in nights(near: now, calendar: calendar) {
            let bedtime = night.bedtime
            let start = bedtime.addingTimeInterval(-Double(self.night.leadMinutes) * 60)
            var end = bedtime.addingTimeInterval(Double(self.night.fallbackMinutes) * 60)
            // An alarm ends the night only when it rings within 16 hours of bedtime.
            if let alarm = nextAlarm(after: bedtime, calendar: calendar)?.date, alarm < bedtime.addingTimeInterval(16 * 3600) {
                end = alarm.addingTimeInterval(Double(self.night.offAfterAlarmMinutes) * 60)
            }
            if now >= start, now < end {
                running = night
            }
        }
        return running
    }

    /// The bedtime of the night running at `now`, or nil when no night is running.
    public func nightStart(at now: Date, calendar: Calendar = .current) -> Date? {
        runningNight(at: now, calendar: calendar)?.bedtime
    }

    /// The phase and level the night asks for at `now`, or nil when no night is running.
    public func target(at now: Date, calendar: Calendar = .current) -> (phase: NightPhase, level: Int)? {
        guard let running = runningNight(at: now, calendar: calendar) else { return nil }
        let minutes = Int((now.timeIntervalSince(running.bedtime) / 60).rounded(.down))
        let phase = night.phase(minutesAfterBedtime: minutes)
        return (phase, phase == .bedtime ? bedtimeLevel(for: running.routine) : night[phase])
    }
}
