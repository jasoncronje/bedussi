import Foundation

/// A hub that lives inside the app. It stands in for the real hub program
/// until that exists, and backs previews, tests and the demo bed.
///
/// It keeps its state in a file, so it comes back the way it was left (PRD 5.10).
public actor SimulatedHub: HubClient {
    /// State the app never sees but that must survive a restart.
    struct Stored: Codable, Equatable {
        var snapshot: HubSnapshot
        /// The schedule level last applied per side, so a manual change is
        /// not overwritten until the schedule itself moves on.
        var scheduledLevels: [String: Int] = [:]
        /// Alarm fire dates whose thermal wake has already started.
        var thermalWakes: [String: Date] = [:]
        var primingEndsAt: Date?
        var lastTick: Date
    }

    public static let snoozeInterval: TimeInterval = 9 * 60
    public static let ringTimeout: TimeInterval = 10 * 60
    static let primingDuration: TimeInterval = 20
    static let baseDegreesPerSecond = 4.0
    static let levelsPerSecond = 2

    private var stored: Stored
    private var published: HubSnapshot?
    private var continuations: [UUID: AsyncStream<HubSnapshot>.Continuation] = [:]
    private var ticker: Task<Void, Never>?
    private let storageURL: URL?
    private let calendar: Calendar

    public init(storageURL: URL? = nil, calendar: Calendar = .current, now: Date = .now) {
        self.storageURL = storageURL
        self.calendar = calendar
        if let storageURL,
           let data = try? Data(contentsOf: storageURL),
           let saved = try? JSONDecoder().decode(Stored.self, from: data) {
            stored = saved
            // Time passed while the hub was down. Do not replay alarms from the gap.
            stored.lastTick = now
        } else {
            stored = Stored(snapshot: .demo, lastTick: now)
        }
    }

    public var snapshot: HubSnapshot { stored.snapshot }

    // MARK: HubClient

    public func snapshots() -> AsyncStream<HubSnapshot> {
        let id = UUID()
        let (stream, continuation) = AsyncStream.makeStream(of: HubSnapshot.self, bufferingPolicy: .bufferingNewest(1))
        continuations[id] = continuation
        continuation.onTermination = { [weak self] _ in
            Task { await self?.removeContinuation(id) }
        }
        continuation.yield(stored.snapshot)
        startTicker()
        return stream
    }

    public func send(_ command: HubCommand) throws {
        try apply(command, now: .now)
        changed()
    }

    public func nights(for side: Side) -> [NightSummary] {
        SimulatedNights.make(side: side, endingOn: .now, calendar: calendar)
    }

    // MARK: Commands

    /// Applies one command at a given time. Public so tests can drive the clock.
    public func apply(_ command: HubCommand, now: Date) throws {
        switch command {
        case .setMode(let mode):
            stored.snapshot.mode = mode
            if mode == .oneSleeper {
                stored.snapshot.right.isOn = stored.snapshot.left.isOn
                stored.snapshot.right.targetLevel = stored.snapshot.left.targetLevel
            }

        case .setPower(let zone, let isOn):
            for side in zone.sides {
                stored.snapshot[side].isOn = isOn
            }

        case .setLevel(let zone, let level):
            for side in zone.sides {
                stored.snapshot[side].targetLevel = stored.snapshot.limits.clamped(level)
            }

        case .prime:
            guard stored.snapshot.hasWater else {
                throw HubError.rejected("Priming needs water in the tank.")
            }
            stored.snapshot.isPriming = true
            stored.primingEndsAt = now.addingTimeInterval(Self.primingDuration)

        case .renameProfile(let side, let name):
            let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else {
                throw HubError.rejected("A profile needs a name.")
            }
            stored.snapshot[profile: side].name = trimmed

        case .setDaySchedule(let side, let weekday, var schedule):
            schedule.bedtimeLevel = stored.snapshot.limits.clamped(schedule.bedtimeLevel)
            for index in schedule.phases.indices {
                schedule.phases[index].level = stored.snapshot.limits.clamped(schedule.phases[index].level)
            }
            stored.snapshot[profile: side].schedule[weekday] = schedule

        case .saveAlarm(let side, var alarm):
            alarm.vibrationIntensity = min(max(alarm.vibrationIntensity, 1), 100)
            alarm.thermalWakeLevel = stored.snapshot.limits.clamped(alarm.thermalWakeLevel)
            if let index = stored.snapshot[profile: side].alarms.firstIndex(where: { $0.id == alarm.id }) {
                stored.snapshot[profile: side].alarms[index] = alarm
            } else {
                stored.snapshot[profile: side].alarms.append(alarm)
            }
            stored.thermalWakes[alarm.id.uuidString] = nil

        case .deleteAlarm(let side, let id):
            stored.snapshot[profile: side].alarms.removeAll { $0.id == id }
            stored.snapshot.activeAlarms.removeAll { $0.id == id }
            stored.thermalWakes[id.uuidString] = nil

        case .previewAlarm(let side, let id):
            guard let alarm = stored.snapshot[profile: side].alarms.first(where: { $0.id == id }) else {
                throw HubError.notFound("that alarm")
            }
            ring(alarm, side: side, now: now)

        case .snoozeAlarm(let id):
            guard let index = stored.snapshot.activeAlarms.firstIndex(where: { $0.id == id }) else {
                throw HubError.notFound("a ringing alarm")
            }
            stored.snapshot.activeAlarms[index].snoozedUntil = now.addingTimeInterval(Self.snoozeInterval)
            stopAlarmSound(for: stored.snapshot.activeAlarms[index])

        case .stopAlarm(let id):
            guard let index = stored.snapshot.activeAlarms.firstIndex(where: { $0.id == id }) else {
                throw HubError.notFound("a ringing alarm")
            }
            stopAlarmSound(for: stored.snapshot.activeAlarms[index])
            stored.snapshot.activeAlarms.remove(at: index)

        case .moveBase(let head, let feet):
            stored.snapshot.base.targetHead = min(max(head, 0), stored.snapshot.baseLimits.maxHead)
            stored.snapshot.base.targetFeet = min(max(feet, 0), stored.snapshot.baseLimits.maxFeet)

        case .savePreset(let side, var preset):
            preset.head = min(max(preset.head, 0), stored.snapshot.baseLimits.maxHead)
            preset.feet = min(max(preset.feet, 0), stored.snapshot.baseLimits.maxFeet)
            if let index = stored.snapshot[profile: side].presets.firstIndex(where: { $0.id == preset.id }) {
                stored.snapshot[profile: side].presets[index] = preset
            } else {
                stored.snapshot[profile: side].presets.append(preset)
            }

        case .deletePreset(let side, let id):
            stored.snapshot[profile: side].presets.removeAll { $0.id == id }

        case .setVolume(let volume):
            stored.snapshot.speaker.volume = min(max(volume, 0), 100)

        case .playSound(let id, let minutes):
            guard stored.snapshot.soundscapes.contains(where: { $0.id == id }) else {
                throw HubError.notFound("that sound")
            }
            stored.snapshot.speaker.playingID = id
            stored.snapshot.speaker.stopsAt = minutes.map { now.addingTimeInterval(Double($0) * 60) }

        case .stopSound:
            stored.snapshot.speaker.playingID = nil
            stored.snapshot.speaker.stopsAt = nil
        }
    }

    // MARK: Time

    /// Moves the simulation forward to `now`. Public so tests can drive the clock.
    public func tick(at now: Date) {
        let elapsed = max(now.timeIntervalSince(stored.lastTick), 0)

        runSchedules(now: now)
        runAlarms(since: stored.lastTick, now: now)
        moveThermals(elapsed: elapsed)
        moveBase(elapsed: elapsed)

        if let end = stored.primingEndsAt, now >= end {
            stored.snapshot.isPriming = false
            stored.primingEndsAt = nil
        }
        if let stopsAt = stored.snapshot.speaker.stopsAt, now >= stopsAt {
            stored.snapshot.speaker.playingID = nil
            stored.snapshot.speaker.stopsAt = nil
        }

        stored.lastTick = now
        changed()
    }

    private func runSchedules(now: Date) {
        for zone in stored.snapshot.mode.zones {
            let key = zone.profileSide.rawValue
            let wanted = stored.snapshot[profile: zone.profileSide].schedule.level(at: now, calendar: calendar)
            let previous = stored.scheduledLevels[key]
            guard wanted != previous else { continue }
            stored.scheduledLevels[key] = wanted
            for side in zone.sides {
                if let wanted {
                    stored.snapshot[side].isOn = true
                    stored.snapshot[side].targetLevel = stored.snapshot.limits.clamped(wanted)
                } else {
                    stored.snapshot[side].isOn = false
                }
            }
        }
    }

    private func runAlarms(since last: Date, now: Date) {
        for zone in stored.snapshot.mode.zones {
            let side = zone.profileSide
            for alarm in stored.snapshot[profile: side].alarms {
                guard let fire = alarm.nextFireDate(after: last, calendar: calendar) else { continue }

                if fire <= now {
                    ring(alarm, side: side, now: now)
                    stored.thermalWakes[alarm.id.uuidString] = nil
                    if alarm.weekdays.isEmpty,
                       let index = stored.snapshot[profile: side].alarms.firstIndex(where: { $0.id == alarm.id }) {
                        stored.snapshot[profile: side].alarms[index].isEnabled = false
                    }
                } else if alarm.thermalWakeMinutes > 0,
                          now >= fire.addingTimeInterval(-Double(alarm.thermalWakeMinutes) * 60),
                          stored.thermalWakes[alarm.id.uuidString] != fire {
                    stored.thermalWakes[alarm.id.uuidString] = fire
                    for target in zone.sides {
                        stored.snapshot[target].isOn = true
                        stored.snapshot[target].targetLevel = stored.snapshot.limits.clamped(alarm.thermalWakeLevel)
                    }
                }
            }
        }

        for index in stored.snapshot.activeAlarms.indices.reversed() {
            let active = stored.snapshot.activeAlarms[index]
            if let until = active.snoozedUntil {
                if now >= until {
                    stored.snapshot.activeAlarms[index].snoozedUntil = nil
                    stored.snapshot.activeAlarms[index].startedAt = now
                    startAlarmSound(for: active)
                }
            } else if now.timeIntervalSince(active.startedAt) >= Self.ringTimeout {
                stopAlarmSound(for: active)
                stored.snapshot.activeAlarms.remove(at: index)
            }
        }
    }

    private func ring(_ alarm: Alarm, side: Side, now: Date) {
        let active = ActiveAlarm(id: alarm.id, side: side, startedAt: now)
        stored.snapshot.activeAlarms.removeAll { $0.id == alarm.id }
        stored.snapshot.activeAlarms.append(active)
        startAlarmSound(for: active)
    }

    private func alarmSoundID(for active: ActiveAlarm) -> String? {
        stored.snapshot[profile: active.side].alarms.first { $0.id == active.id }?.soundID
    }

    private func startAlarmSound(for active: ActiveAlarm) {
        guard let soundID = alarmSoundID(for: active) else { return }
        stored.snapshot.speaker.playingID = soundID
        stored.snapshot.speaker.stopsAt = nil
    }

    private func stopAlarmSound(for active: ActiveAlarm) {
        guard let soundID = alarmSoundID(for: active), stored.snapshot.speaker.playingID == soundID else { return }
        stored.snapshot.speaker.playingID = nil
        stored.snapshot.speaker.stopsAt = nil
    }

    private func moveThermals(elapsed: TimeInterval) {
        let step = Int(elapsed.rounded()) * Self.levelsPerSecond
        guard step > 0 else { return }
        for side in Side.allCases {
            let goal = stored.snapshot[side].isOn ? stored.snapshot[side].targetLevel : 0
            let current = stored.snapshot[side].currentLevel
            stored.snapshot[side].currentLevel = current + min(max(goal - current, -step), step)
        }
    }

    private func moveBase(elapsed: TimeInterval) {
        let step = elapsed * Self.baseDegreesPerSecond
        guard step > 0 else { return }
        let base = stored.snapshot.base
        stored.snapshot.base.head = base.head + min(max(base.targetHead - base.head, -step), step)
        stored.snapshot.base.feet = base.feet + min(max(base.targetFeet - base.feet, -step), step)
    }

    // MARK: Plumbing

    private func changed() {
        guard stored.snapshot != published else { return }
        published = stored.snapshot
        for continuation in continuations.values {
            continuation.yield(stored.snapshot)
        }
        save()
    }

    private func save() {
        guard let storageURL else { return }
        do {
            try JSONEncoder().encode(stored).write(to: storageURL, options: .atomic)
        } catch {
            // The demo bed still works without its file; it just forgets on relaunch.
        }
    }

    private func startTicker() {
        guard ticker == nil else { return }
        ticker = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(1))
                await self?.tick(at: .now)
            }
        }
    }

    private func removeContinuation(_ id: UUID) {
        continuations[id] = nil
        if continuations.isEmpty {
            ticker?.cancel()
            ticker = nil
        }
    }
}
