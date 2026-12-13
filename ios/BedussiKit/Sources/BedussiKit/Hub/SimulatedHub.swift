import Foundation

/// A hub that lives inside the app. It stands in for the real hub program
/// until that exists, and backs previews, tests and the demo bed.
///
/// It keeps its state in a file, so it comes back the way it was left (PRD 5.10).
public actor SimulatedHub: HubClient {
    /// State the app never sees but that must survive a restart.
    struct Stored: Codable, Equatable {
        var snapshot: HubSnapshot
        /// The night's level last applied per profile, so a manual change is
        /// not overwritten until the schedule itself moves on.
        var scheduledLevels: [String: Int] = [:]
        /// Alarm fire dates whose thermal wake has already started.
        var thermalWakes: [String: Date] = [:]
        var primingEndsAt: Date?
        var lastTick: Date
    }

    public static let snoozeInterval = TimeInterval(HubCommand.snoozeMinutes * 60)
    /// As on the hub: an alarm rings for 3 minutes unless stopped.
    public static let ringTimeout: TimeInterval = 3 * 60
    static let primingDuration: TimeInterval = 20
    static let baseDegreesPerSecond = 4.0
    static let levelsPerSecond = 2

    private var stored: Stored
    private var published: HubSnapshot?
    private var continuations: [UUID: AsyncStream<HubSnapshot>.Continuation] = [:]
    private var ticker: Task<Void, Never>?
    private let storageURL: URL?
    private let calendar: Calendar
    /// Presence labels. Kept in memory only: the demo bed has no sensors to tune.
    private var labels: [PresenceLabel] = []
    /// The sound a preview plays, so `stopPreview` stops only that.
    private var previewSoundID: String?
    private var nextLabelID: Int64 = 1
    /// Nights and naps with their hand edits, made up on first use and kept
    /// in memory only.
    private var sessions: DemoSessions?

    /// `initial` is the state a hub without a saved one starts from.
    public init(storageURL: URL? = nil, calendar: Calendar = .current, now: Date = .now, initial: HubSnapshot = .demo) {
        self.storageURL = storageURL
        self.calendar = calendar
        if let storageURL,
           let data = try? Data(contentsOf: storageURL),
           let saved = try? JSONDecoder().decode(Stored.self, from: data) {
            stored = saved
            // Time passed while the hub was down. Do not replay alarms from the gap.
            stored.lastTick = now
            // Saved before the demo bed had the setting.
            stored.snapshot.dailyPrime = stored.snapshot.dailyPrime ?? DailyPrime()
        } else {
            stored = Stored(snapshot: initial, lastTick: now)
        }
        for index in stored.snapshot.profiles.indices where stored.snapshot.profiles[index].revision == nil {
            stored.snapshot.profiles[index].revision = UUID().uuidString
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

    /// The side's nights and naps, hand edits included.
    public func nights(for side: Side) -> [NightSummary] {
        demoSessions().nights(for: side)
    }

    // MARK: Sleep sessions

    private func demoSessions() -> DemoSessions {
        if let sessions { return sessions }
        let made = DemoSessions(now: .now, calendar: calendar)
        sessions = made
        return made
    }

    public func sessions(for who: SleepSession.Who? = nil, includingDeleted: Bool = false, limit: Int = 100) -> [SleepSession] {
        demoSessions().list(for: who, includingDeleted: includingDeleted, limit: limit)
    }

    public func editSession(id: Int64, _ edit: SessionEdit) throws -> SleepSession {
        var all = demoSessions()
        let session = try all.edit(id: id, edit)
        sessions = all
        return session
    }

    public func deleteSession(id: Int64) throws -> SleepSession {
        try editSession(id: id, SessionEdit(deleted: true))
    }

    public func sessionSettings() -> SessionSettingsState {
        sessionSettings(now: .now)
    }

    /// As `sessionSettings()`, at a given time. Public so tests can drive the clock.
    public func sessionSettings(now: Date) -> SessionSettingsState {
        var all = demoSessions()
        let state = all.status(now: now)
        sessions = all
        return state
    }

    public func setSessionSettings(_ change: SessionSettingsChange) throws -> SessionSettingsState {
        try setSessionSettings(change, now: .now)
    }

    public func setSessionSettings(_ change: SessionSettingsChange, now: Date) throws -> SessionSettingsState {
        var all = demoSessions()
        let state = try all.change(change, now: now)
        sessions = all
        return state
    }

    public func rebuildSessions() throws -> SessionSettingsState {
        try rebuildSessions(now: .now)
    }

    public func rebuildSessions(now: Date) throws -> SessionSettingsState {
        var all = demoSessions()
        let state = try all.rebuild(now: now)
        sessions = all
        return state
    }

    public func presenceLabels(limit: Int = 100) -> [PresenceLabel] {
        Array(labels.reversed().prefix(limit))
    }

    public func addPresenceLabel(side: Side, state: PresenceLabel.State) -> PresenceLabel {
        let label = PresenceLabel(id: nextLabelID, side: side, state: state, at: .now, device: "demo")
        nextLabelID += 1
        labels.append(label)
        return label
    }

    public func removePresenceLabel(id: Int64) {
        labels.removeAll { $0.id == id }
    }

    // MARK: Custom tones (the demo keeps only their names)

    public func addTone(_ audio: Data, name: String, progress: @escaping @Sendable (Double) -> Void) throws -> Soundscape {
        guard !audio.isEmpty else { throw HubError.rejected("that file has no audio the hub can play") }
        progress(1)
        let tone = Soundscape(id: "custom-\(UUID().uuidString.prefix(8).lowercased())", name: name, symbol: "music.note", isCustom: true)
        stored.snapshot.alarmTones.append(tone)
        changed()
        return tone
    }

    public func renameTone(id: String, name: String) throws {
        guard let i = stored.snapshot.alarmTones.firstIndex(where: { $0.id == id && $0.isCustom }) else {
            throw HubError.notFound("that tone")
        }
        stored.snapshot.alarmTones[i].name = name
        changed()
    }

    public func removeTone(id: String) throws {
        guard stored.snapshot.alarmTones.contains(where: { $0.id == id && $0.isCustom }) else {
            throw HubError.notFound("that tone")
        }
        stored.snapshot.alarmTones.removeAll { $0.id == id }
        changed()
    }

    // MARK: Commands

    /// Applies one command at a given time. Public so tests can drive the clock.
    public func apply(_ command: HubCommand, now: Date) throws {
        switch command {
        case .setPower(let zone, let isOn):
            for side in zone.sides {
                if isOn && !stored.snapshot[side].isOn {
                    let owner = stored.snapshot.profiles.first { !$0.isPaused && $0.zone.sides.contains(side) }
                    let level = owner?.startLevel(at: now, calendar: calendar) ?? 0
                    stored.snapshot[side].targetLevel = stored.snapshot.limits.clamped(level)
                }
                stored.snapshot[side].isOn = isOn
                stored.snapshot[side].coolFastUntil = nil
            }

        case .setLevel(let zone, let level):
            for side in zone.sides {
                stored.snapshot[side].targetLevel = stored.snapshot.limits.clamped(level)
                stored.snapshot[side].coolFastUntil = nil
            }

        case .coolFast(let zone, let minutes):
            for side in zone.sides {
                stored.snapshot[side].isOn = true
                stored.snapshot[side].targetLevel = stored.snapshot.limits.minLevel
                stored.snapshot[side].coolFastUntil = now.addingTimeInterval(Double(max(minutes, 1)) * 60)
            }

        case .prime:
            guard stored.snapshot.hasWater else {
                throw HubError.rejected("Priming needs water in the tank.")
            }
            stored.snapshot.isPriming = true
            stored.primingEndsAt = now.addingTimeInterval(Self.primingDuration)

        case .setNightStart(let mode):
            // Stored only: the demo bed has no presence to start a night from.
            stored.snapshot.nightStart = NightStart(mode: mode, earlyStarts: stored.snapshot.nightStart?.earlyStarts ?? [])

        case .setDailyPrime(let enabled, let time):
            // Stored only: the demo bed primes when asked, never by itself.
            stored.snapshot.dailyPrime = DailyPrime(enabled: enabled, time: time, last: stored.snapshot.dailyPrime?.last)

        case .saveProfile(let profile):
            try save(profile, conflicts: nil)
        case .claimProfile(let profile, let conflicts):
            try save(profile, conflicts: conflicts)

        case .deleteProfile(let id):
            guard stored.snapshot.profiles.count > 1 else {
                throw HubError.rejected("The bed needs at least one profile.")
            }
            stored.snapshot.profiles.removeAll { $0.id == id }
            stored.snapshot.activeAlarms.removeAll { $0.profileID == id }
            stored.scheduledLevels[id.uuidString] = nil

        case .startNap(let profileID, let minutes):
            guard let index = stored.snapshot.profiles.firstIndex(where: { $0.id == profileID }) else {
                throw HubError.notFound("that profile")
            }
            stored.snapshot.profiles[index].napEndsAt = now.addingTimeInterval(Double(max(minutes, 1)) * 60)
            for side in stored.snapshot.profiles[index].zone.sides {
                stored.snapshot[side].isOn = true
            }

        case .cancelNap(let profileID):
            guard let index = stored.snapshot.profiles.firstIndex(where: { $0.id == profileID }) else {
                throw HubError.notFound("that profile")
            }
            stored.snapshot.profiles[index].napEndsAt = nil

        case .previewAlarm(let alarm, _):
            guard !stored.snapshot.activeAlarms.contains(where: \.isRinging) else {
                throw HubError.rejected("an alarm is ringing")
            }
            guard alarm.vibrates || alarm.soundID != nil else {
                throw HubError.rejected("a preview needs vibration or a sound")
            }
            // The demo bed has no motor: only the sound shows, for a few seconds.
            if let soundID = alarm.soundID {
                stored.snapshot.speaker.playingID = soundID
                stored.snapshot.speaker.stopsAt = now.addingTimeInterval(Double(HubCommand.previewSeconds))
                previewSoundID = soundID
            }

        case .stopPreview:
            if let id = previewSoundID, stored.snapshot.speaker.playingID == id {
                stored.snapshot.speaker.playingID = nil
                stored.snapshot.speaker.stopsAt = nil
            }
            previewSoundID = nil

        case .snoozeAlarm(let id):
            guard let index = stored.snapshot.activeAlarms.firstIndex(where: { $0.id == id }) else {
                throw HubError.notFound("a ringing alarm")
            }
            stored.snapshot.activeAlarms[index].snoozedUntil = now.addingTimeInterval(Self.snoozeInterval)
            stored.snapshot.activeAlarms[index].ringsUntil = nil
            stopAlarmSound(for: stored.snapshot.activeAlarms[index])

        case .stopHubAlarm(let id):
            guard stored.snapshot.unmatchedRing?.id == id else { throw HubError.notFound("a ringing alarm") }
            stored.snapshot.unmatchedRing = nil

        case .stopAlarm(let id):
            guard let index = stored.snapshot.activeAlarms.firstIndex(where: { $0.id == id }) else {
                throw HubError.notFound("a ringing alarm")
            }
            finish(stored.snapshot.activeAlarms.remove(at: index))

        case .moveBase(let head, let feet):
            stored.snapshot.base.targetHead = min(max(head, 0), stored.snapshot.baseLimits.maxHead)
            stored.snapshot.base.targetFeet = min(max(feet, 0), stored.snapshot.baseLimits.maxFeet)

        case .savePreset(var preset):
            preset.head = min(max(preset.head, 0), stored.snapshot.baseLimits.maxHead)
            preset.feet = min(max(preset.feet, 0), stored.snapshot.baseLimits.maxFeet)
            if let index = stored.snapshot.presets.firstIndex(where: { $0.id == preset.id }) {
                stored.snapshot.presets[index] = preset
            } else {
                stored.snapshot.presets.append(preset)
            }

        case .deletePreset(let id):
            stored.snapshot.presets.removeAll { $0.id == id }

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

        case .setTapAction(let side, let gesture, let action):
            var taps = stored.snapshot.taps ?? TapSettings()
            taps[side][gesture] = action?.checked
            stored.snapshot.taps = taps

        case .setEndel(let enabled):
            let endel = [
                Soundscape(id: "endel-sleep", name: "Endel Sleep", symbol: "moon.stars"),
                Soundscape(id: "endel-rain", name: "Endel Rainy Outside", symbol: "cloud.rain"),
            ]
            let ids = Set(endel.map(\.id))
            stored.snapshot.speaker.endel = enabled
            stored.snapshot.soundscapes.removeAll { ids.contains($0.id) }
            if enabled {
                stored.snapshot.soundscapes += endel
            } else if let playing = stored.snapshot.speaker.playingID, ids.contains(playing) {
                stored.snapshot.speaker.playingID = nil
                stored.snapshot.speaker.stopsAt = nil
            }
        }
    }

    private func save(_ draft: Profile, conflicts: [HubCommand.ConfirmedOwner]?) throws {
        var profile = draft
        profile.taps = profile.taps.map(\.checked)
        profile.name = profile.name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !profile.name.isEmpty else {
            throw HubError.rejected("A profile needs a name.")
        }
        let limits = stored.snapshot.limits
        for phase in NightPhase.allCases {
            profile.night[phase] = limits.clamped(profile.night[phase])
        }
        for index in profile.alarms.indices {
            profile.alarms[index].vibrationIntensity = min(max(profile.alarms[index].vibrationIntensity, 1), 100)
            profile.alarms[index].thermalWakeLevel = limits.clamped(profile.alarms[index].thermalWakeLevel)
        }
        if stored.snapshot.profileWithSameName(as: profile) != nil {
            throw HubError.rejected(HubSnapshot.duplicateNameMessage(profile.name))
        }
        let existing = stored.snapshot.profiles.firstIndex { $0.id == profile.id }
        // Like the hub: a new profile, a resume or a side change may not
        // share a side with another active profile. Same side and paused
        // state keeps whatever conflict was already stored.
        let isUnchanged = existing.map {
            let old = stored.snapshot.profiles[$0]
            return old.zone == profile.zone && old.isPaused == profile.isPaused
        } ?? false
        let stale = HubError.rejected("Profiles changed. Reopen the profile and review the latest settings.")
        guard stored.snapshot.profile(profile.id)?.revision == profile.revision else { throw stale }
        if let conflicts {
            let owners = stored.snapshot.profiles.filter { profile.conflicts(with: $0) }
            let expected = try owners.map(HubCommand.ConfirmedOwner.init)
            guard !owners.isEmpty, conflicts.count == expected.count, Set(conflicts) == Set(expected) else {
                throw stale
            }
            // All checks passed. Commit both sides before publishing a snapshot.
            for index in stored.snapshot.profiles.indices where profile.conflicts(with: stored.snapshot.profiles[index]) {
                let id = stored.snapshot.profiles[index].id
                stored.snapshot.profiles[index].isPaused = true
                stored.snapshot.profiles[index].revision = UUID().uuidString
                stored.scheduledLevels[id.uuidString] = nil
            }
        } else if !isUnchanged, let other = stored.snapshot.profiles.first(where: { profile.conflicts(with: $0) }) {
            throw HubError.rejected(HubSnapshot.conflictMessage(profile, blockedBy: other))
        }
        profile.revision = UUID().uuidString
        if let index = existing {
            let old = stored.snapshot.profiles[index]
            profile.napEndsAt = old.napEndsAt
            profile.taps = profile.taps ?? old.taps
            if profile.isPaused {
                stored.scheduledLevels[profile.id.uuidString] = nil
            }
            for alarm in old.alarms where !profile.alarms.contains(alarm) {
                stored.thermalWakes[alarm.id.uuidString] = nil
                stored.snapshot.activeAlarms.removeAll { $0.id == alarm.id && !profile.alarms.contains { $0.id == alarm.id } }
            }
            stored.snapshot.profiles[index] = profile
        } else {
            stored.snapshot.profiles.append(profile)
        }
    }

    // MARK: Time

    /// Moves the simulation forward to `now`. Public so tests can drive the clock.
    public func tick(at now: Date) {
        let elapsed = max(now.timeIntervalSince(stored.lastTick), 0)

        runBedtimes(since: stored.lastTick, now: now)
        runCoolFast(now: now)
        runNights(now: now)
        runAlarms(since: stored.lastTick, now: now)
        runNaps(now: now)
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

    /// At each profile's bedtime the Base and speaker do what that profile asked.
    /// They are shared, so the profile whose bedtime came last has the final say.
    private func runBedtimes(since last: Date, now: Date) {
        // A bedtime long past (the demo bed was not ticking) is not caught up.
        let last = max(last, now.addingTimeInterval(-5 * 60))
        for profile in stored.snapshot.profiles where profile.isRunning {
            guard let night = profile.nights(near: now, calendar: calendar).last(where: { $0.bedtime > last && $0.bedtime <= now })
            else { continue }
            if let presetID = profile.bedtimePresetID(for: night.routine),
               let preset = stored.snapshot.presets.first(where: { $0.id == presetID }) {
                stored.snapshot.base.targetHead = preset.head
                stored.snapshot.base.targetFeet = preset.feet
            }
            if let sound = profile.bedtimeSound(for: night.routine),
               stored.snapshot.soundscapes.contains(where: { $0.id == sound.soundID }) {
                stored.snapshot.speaker.playingID = sound.soundID
                stored.snapshot.speaker.stopsAt = sound.timerMinutes.map { now.addingTimeInterval(Double($0) * 60) }
            }
        }
    }

    private func runCoolFast(now: Date) {
        for profile in stored.snapshot.profiles {
            for side in profile.zone.sides {
                guard let until = stored.snapshot[side].coolFastUntil, now >= until else { continue }
                stored.snapshot[side].coolFastUntil = nil
                // Forget what the night last applied, so it sets its level again.
                stored.scheduledLevels[profile.id.uuidString] = nil
                if profile.target(at: now, calendar: calendar) == nil || !profile.isRunning {
                    stored.snapshot[side].isOn = false
                }
            }
        }
    }

    private func runNights(now: Date) {
        for profile in stored.snapshot.profiles where !profile.isPaused {
            let key = profile.id.uuidString
            let wanted = profile.isAway ? nil : profile.target(at: now, calendar: calendar)?.level
            let previous = stored.scheduledLevels[key]
            guard wanted != previous else { continue }
            stored.scheduledLevels[key] = wanted
            for side in profile.zone.sides where stored.snapshot[side].coolFastUntil == nil {
                if let wanted {
                    stored.snapshot[side].isOn = true
                    stored.snapshot[side].targetLevel = stored.snapshot.limits.clamped(wanted)
                } else if profile.napEndsAt == nil {
                    stored.snapshot[side].isOn = false
                }
            }
        }
    }

    private func runAlarms(since last: Date, now: Date) {
        for profileIndex in stored.snapshot.profiles.indices where stored.snapshot.profiles[profileIndex].isRunning {
            let profile = stored.snapshot.profiles[profileIndex]
            for alarm in profile.alarms {
                guard let fire = alarm.nextFireDate(after: last, calendar: calendar) else { continue }

                if fire <= now {
                    ring(ActiveAlarm(id: alarm.id, profileID: profile.id, startedAt: now))
                    stored.thermalWakes[alarm.id.uuidString] = nil
                    if alarm.weekdays.isEmpty,
                       let index = profile.alarms.firstIndex(where: { $0.id == alarm.id }) {
                        stored.snapshot.profiles[profileIndex].alarms[index].isEnabled = false
                        stored.snapshot.profiles[profileIndex].revision = UUID().uuidString
                    }
                } else if alarm.thermalWakeMinutes > 0,
                          now >= fire.addingTimeInterval(-Double(alarm.thermalWakeMinutes) * 60),
                          stored.thermalWakes[alarm.id.uuidString] != fire {
                    stored.thermalWakes[alarm.id.uuidString] = fire
                    for side in profile.zone.sides {
                        stored.snapshot[side].isOn = true
                        stored.snapshot[side].targetLevel = stored.snapshot.limits.clamped(alarm.thermalWakeLevel)
                        stored.snapshot[side].coolFastUntil = nil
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
                    stored.snapshot.activeAlarms[index].ringsUntil = now.addingTimeInterval(Self.ringTimeout)
                    startAlarmSound(for: active)
                }
            } else if now.timeIntervalSince(active.startedAt) >= Self.ringTimeout {
                finish(stored.snapshot.activeAlarms.remove(at: index))
            }
        }
    }

    private func runNaps(now: Date) {
        for index in stored.snapshot.profiles.indices {
            let profile = stored.snapshot.profiles[index]
            guard let end = profile.napEndsAt, now >= end else { continue }
            stored.snapshot.profiles[index].napEndsAt = nil
            ring(ActiveAlarm(id: UUID(), profileID: profile.id, startedAt: now, isNap: true))
            if profile.target(at: now, calendar: calendar) == nil {
                for side in profile.zone.sides {
                    stored.snapshot[side].isOn = false
                }
            }
        }
    }

    private func ring(_ active: ActiveAlarm) {
        var active = active
        active.ringsUntil = active.startedAt.addingTimeInterval(Self.ringTimeout)
        stored.snapshot.activeAlarms.removeAll { $0.id == active.id }
        stored.snapshot.activeAlarms.append(active)
        startAlarmSound(for: active)
    }

    /// An alarm that was stopped or rang out. The Base goes flat if its profile asked for that.
    private func finish(_ active: ActiveAlarm) {
        stopAlarmSound(for: active)
        if !active.isNap, stored.snapshot.profile(active.profileID)?.base.flatAfterAlarm == true {
            stored.snapshot.base.targetHead = 0
            stored.snapshot.base.targetFeet = 0
        }
    }

    private func alarmSoundID(for active: ActiveAlarm) -> String? {
        stored.snapshot.profile(active.profileID)?.alarms.first { $0.id == active.id }?.soundID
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
