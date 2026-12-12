import Foundation

/// The demo bed's nights and naps, with hand edits, session settings and
/// rebuilds that follow the hub's rules (`docs/API.md`, Hand edits; Rebuilds
/// and hindsight). Kept in memory: a relaunch starts from the made-up
/// sessions again.
struct DemoSessions {
    /// As the bed's sensors saw them: what a rebuild works from.
    private let sensed: [SleepSession]
    private(set) var sessions: [SleepSession]
    private var state: SessionSettingsState
    /// The rebuild that is running: when it ends, and how it went.
    private var running: (endsAt: Date, run: SessionRebuild.Run)?
    private let calendar: Calendar

    /// Long enough to see it run.
    static let rebuildSeconds: TimeInterval = 4
    static let maxEditSeconds: TimeInterval = 36 * 3600

    init(now: Date, calendar: Calendar) {
        self.calendar = calendar
        var made: [SleepSession] = []
        for side in Side.allCases {
            for night in SimulatedNights.make(side: side, endingOn: now, calendar: calendar) {
                made.append(Self.night(night, calendar: calendar))
                if let nap = Self.nap(after: night, now: now, calendar: calendar) { made.append(nap) }
            }
        }
        sensed = made
        sessions = made
        // Made up: the hindsight rerun after this morning's nights closed.
        let lastOut = made.filter { $0.bedOut <= now }.map(\.bedOut).max() ?? now
        let at = min(lastOut.addingTimeInterval(16 * 60), now)
        state = SessionSettingsState(rebuild: SessionRebuild(last: SessionRebuild.Run(
            reason: "hindsight", at: at, from: at.addingTimeInterval(-2 * 86_400), to: at, changed: 1, unchanged: 3
        )))
    }

    // MARK: Reading

    func list(for who: SleepSession.Who?, includingDeleted: Bool, limit: Int) -> [SleepSession] {
        let shown = sessions.filter { (who == nil || $0.who == who) && (includingDeleted || !$0.deleted) }
        return Array(shown.sorted { $0.bedOut > $1.bedOut }.prefix(max(limit, 1)))
    }

    /// The side's nights and naps for the Sleep screen, as they count now,
    /// with points from each one's in to its out time.
    func nights(for side: Side) -> [NightSummary] {
        list(for: SleepSession.Who(side), includingDeleted: false, limit: .max).map { session in
            var random = SplitMix64(seed: UInt64(truncatingIfNeeded: session.id) &* 31 &+ 7)
            let restingRate = Double.random(in: 52...62, using: &random) + (side == .left ? 0 : 4)
            let breathing = Double.random(in: 12.5...15.5, using: &random)
            let hrv = Double.random(in: 35...65, using: &random)
            let samples = SimulatedNights.samples(from: session.bedIn, to: session.bedOut, restingRate: restingRate, breathing: breathing, hrv: hrv, using: &random)
            var night = NightSummary(id: "session-\(session.id)", side: side, bedIn: session.bedIn, bedOut: session.bedOut, samples: samples)
            night.kind = session.kind
            night.sessionID = session.id
            return night
        }
    }

    /// The settings and the rebuild, finishing one that has run its time.
    mutating func status(now: Date) -> SessionSettingsState {
        if let running, now >= running.endsAt {
            state.rebuild.last = running.run
            self.running = nil
        }
        state.rebuild.running = running != nil
        return state
    }

    // MARK: Hand edits

    mutating func edit(id: Int64, _ edit: SessionEdit) throws -> SleepSession {
        guard let index = sessions.firstIndex(where: { $0.id == id }) else { throw HubError.notFound("that session") }
        var session = sessions[index]
        guard edit.kind != nil || edit.bedIn != nil || edit.bedOut != nil || edit.deleted != nil else {
            throw HubError.rejected("nothing to change: send kind, inMs, outMs or deleted")
        }
        if session.deleted, edit.deleted != false {
            throw HubError.rejected("the session is deleted; bring it back first")
        }
        if edit.deleted == true {
            session.deleted = true
            sessions[index] = session
            return session
        }

        let bedIn = edit.bedIn ?? session.bedIn
        let bedOut = edit.bedOut ?? session.bedOut
        guard bedOut > bedIn else { throw HubError.rejected("outMs must be after inMs") }
        guard bedOut.timeIntervalSince(bedIn) <= Self.maxEditSeconds else {
            throw HubError.rejected("a session can be at most 36 h long")
        }
        // Deleted sessions hold no time: another may take it, which then blocks the way back.
        let isTaken = sessions.contains { $0.id != id && $0.who == session.who && !$0.deleted && $0.bedIn < bedOut && $0.bedOut > bedIn }
        guard !isTaken else { throw HubError.rejected("another session covers part of that time") }

        let kind = edit.kind ?? session.kind
        if kind != session.kind || bedIn != session.bedIn || bedOut != session.bedOut {
            session.original = session.original ?? SleepSession.Original(kind: session.kind, bedIn: session.bedIn, bedOut: session.bedOut)
            session.edited = true
        }
        session.kind = kind
        if bedIn != session.bedIn || bedOut != session.bedOut {
            Self.move(&session, bedIn: bedIn, bedOut: bedOut, calendar: calendar)
        }
        session.deleted = false
        sessions[index] = session
        return session
    }

    /// Cuts the stretches to the new times and stretches the first and last
    /// to reach them; time in bed, exits and the wake date follow.
    private static func move(_ session: inout SleepSession, bedIn: Date, bedOut: Date, calendar: Calendar) {
        var stretches = session.stretches.compactMap { stretch -> [Date]? in
            guard stretch.count == 2 else { return nil }
            let from = max(stretch[0], bedIn), to = min(stretch[1], bedOut)
            return to > from ? [from, to] : nil
        }
        if stretches.isEmpty { stretches = [[bedIn, bedOut]] }
        stretches[0][0] = bedIn
        stretches[stretches.count - 1][1] = bedOut
        session.bedIn = bedIn
        session.bedOut = bedOut
        session.stretches = stretches
        session.inBedMs = stretches.reduce(0) { $0 + SessionEdit.milliseconds($1[1]) - SessionEdit.milliseconds($1[0]) }
        session.exits = stretches.count - 1
        session.exitMs = SessionEdit.milliseconds(bedOut) - SessionEdit.milliseconds(bedIn) - session.inBedMs
        session.date = wakeDate(bedOut, calendar: calendar)
    }

    // MARK: Settings and rebuilds

    mutating func change(_ change: SessionSettingsChange, now: Date) throws -> SessionSettingsState {
        var settings = state.settings
        settings.shortestMinutes = change.shortestMinutes ?? settings.shortestMinutes
        settings.nightMinutes = change.nightMinutes ?? settings.nightMinutes
        settings.longExitMinutes = change.longExitMinutes ?? settings.longExitMinutes
        settings.onChange = change.onChange ?? settings.onChange
        guard SessionSettings.shortestRange.contains(settings.shortestMinutes) else { throw HubError.rejected("shortest session must be 1 min to 24 h") }
        guard SessionSettings.nightRange.contains(settings.nightMinutes) else { throw HubError.rejected("night cutoff must be 1 min to 24 h") }
        guard settings.nightMinutes >= settings.shortestMinutes else { throw HubError.rejected("night cutoff can't be shorter than the shortest session") }
        guard SessionSettings.longExitRange.contains(settings.longExitMinutes) else { throw HubError.rejected("long-exit limit must be 15 min to 12 h") }

        let rulesChanged = settings.shortestMinutes != state.settings.shortestMinutes
            || settings.nightMinutes != state.settings.nightMinutes
            || settings.longExitMinutes != state.settings.longExitMinutes
        state.settings = settings
        if let mode = change.bedMode {
            state.bedMode = mode
            // The demo bed's two profiles sleep a side each.
            if case .mode(let fixed) = mode { state.bedModeInUse = fixed } else { state.bedModeInUse = .twoSleepers }
        }
        // Busy: the one that is running started under the old values.
        if rulesChanged, settings.onChange == .rebuild, running == nil || now >= (running?.endsAt ?? now) {
            _ = status(now: now)
            start(reason: "settings", now: now)
        }
        return status(now: now)
    }

    mutating func rebuild(now: Date) throws -> SessionSettingsState {
        guard !status(now: now).rebuild.running else { throw HubError.rejected("a rebuild is already running") }
        start(reason: "manual", now: now)
        return status(now: now)
    }

    /// Works the sensed sessions out again under the settings of now: under
    /// the shortest they go, the night cutoff decides night or nap. Sessions
    /// edited or deleted by hand stay, and hold back whatever overlaps them.
    /// The long-exit limit changes nothing here: the demo bed keeps no
    /// stretches apart from the ones it made up.
    private mutating func start(reason: String, now: Date) {
        let from = now.addingTimeInterval(-Double(state.rebuild.retentionDays) * 86_400)
        var run = SessionRebuild.Run(reason: reason, at: now, from: from, to: now)
        for seen in sensed where seen.bedIn >= from && seen.bedOut <= now {
            let index = sessions.firstIndex { $0.id == seen.id }
            if let index, sessions[index].edited || sessions[index].deleted {
                run.protected += 1
                continue
            }
            var rebuilt = seen
            rebuilt.kind = seen.minutesInBed >= state.settings.nightMinutes ? .night : .nap
            let keeps = seen.minutesInBed >= state.settings.shortestMinutes
            switch (index, keeps) {
            case (nil, false):
                break
            case (nil, true):
                let isHeld = sessions.contains { $0.who == seen.who && $0.bedIn < seen.bedOut && $0.bedOut > seen.bedIn }
                if isHeld {
                    run.protected += 1
                } else {
                    sessions.append(rebuilt)
                    run.added += 1
                }
            case (let index?, false):
                sessions.remove(at: index)
                run.removed += 1
            case (let index?, true):
                if sessions[index] == rebuilt {
                    run.unchanged += 1
                } else {
                    sessions[index] = rebuilt
                    run.changed += 1
                }
            }
        }
        running = (now.addingTimeInterval(Self.rebuildSeconds), run)
    }

    // MARK: Making them up

    static func wakeDate(_ date: Date, calendar: Calendar) -> String {
        let parts = calendar.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", parts.year ?? 0, parts.month ?? 0, parts.day ?? 0)
    }

    private static func seed(_ night: NightSummary, calendar: Calendar) -> UInt64 {
        let day = UInt64(calendar.ordinality(of: .day, in: .era, for: night.bedOut) ?? 0)
        return day &* 4 &+ (night.side == .left ? 0 : 2)
    }

    /// A simulated night as a session: some have a trip out of bed or two.
    private static func night(_ night: NightSummary, calendar: Calendar) -> SleepSession {
        let seed = seed(night, calendar: calendar)
        var random = SplitMix64(seed: seed &* 977 &+ 13)
        let length = night.bedOut.timeIntervalSince(night.bedIn)
        var stretches: [[Date]] = []
        var from = night.bedIn
        for share in [0.42, 0.74].prefix(Int.random(in: 0...2, using: &random)) {
            let out = night.bedIn.addingTimeInterval((length * (share + .random(in: -0.08...0.08, using: &random)) / 60).rounded() * 60)
            let back = out.addingTimeInterval(Double(Int.random(in: 3...12, using: &random)) * 60)
            stretches.append([from, out])
            from = back
        }
        stretches.append([from, night.bedOut])
        let total = SessionEdit.milliseconds(night.bedOut) - SessionEdit.milliseconds(night.bedIn)
        let inBed = stretches.reduce(0) { $0 + SessionEdit.milliseconds($1[1]) - SessionEdit.milliseconds($1[0]) }
        return SleepSession(
            id: Int64(seed), who: SleepSession.Who(night.side), kind: .night, date: wakeDate(night.bedOut, calendar: calendar),
            bedIn: night.bedIn, bedOut: night.bedOut, inBedMs: inBed, exits: stretches.count - 1, exitMs: total - inBed, stretches: stretches
        )
    }

    /// On about one day in three, a nap that afternoon, if it is over by now.
    private static func nap(after night: NightSummary, now: Date, calendar: Calendar) -> SleepSession? {
        let seed = seed(night, calendar: calendar) &+ 1
        var random = SplitMix64(seed: seed &* 613 &+ 5)
        guard Double.random(in: 0...1, using: &random) < 0.35 else { return nil }
        let day = calendar.startOfDay(for: night.bedOut)
        let bedIn = day.addingTimeInterval(Double(Int.random(in: 13 * 60...15 * 60 + 30, using: &random)) * 60)
        let bedOut = bedIn.addingTimeInterval(Double(Int.random(in: 20...75, using: &random)) * 60)
        guard bedOut <= now else { return nil }
        return SleepSession(
            id: Int64(seed), who: SleepSession.Who(night.side), kind: .nap, date: wakeDate(bedOut, calendar: calendar),
            bedIn: bedIn, bedOut: bedOut, inBedMs: SessionEdit.milliseconds(bedOut) - SessionEdit.milliseconds(bedIn), stretches: [[bedIn, bedOut]]
        )
    }
}
