import Foundation
import Testing
@testable import BedussiKit

/// Sessions, their settings, hand edits and rebuilds, against the JSON in
/// docs/API.md (Sessions and metrics, Session settings, Hand edits).
@Suite struct SessionTests {
    private func object(_ data: Data) throws -> [String: Any] {
        try #require(try JSONSerialization.jsonObject(with: data) as? [String: Any])
    }

    // MARK: The hub's JSON

    @Test func readsTheHubsSession() throws {
        let json = """
        {"session":{"id":12,"who":"left","kind":"night","date":"2026-12-09",
         "inMs":1796770800000,"outMs":1796799600000,"inBedMs":27360000,
         "exits":1,"exitMs":480000,"unknownMs":0,"dataGap":false,
         "stretches":[[1796770800000,1796782200000],[1796782680000,1796799600000]],
         "summary":{"hr":{"avg":58.3,"low":54.0,"high":63.1,"coverage":0.92},
                    "br":{"avg":14.1,"low":12.9,"high":15.4,"coverage":0.85},
                    "hrv":{"avg":47.0,"low":31.2,"high":66.0,"coverage":0.8},
                    "bedTemp":{"avg":30.1,"low":29.6,"high":30.8,"coverage":1.0},
                    "windows":2742},
         "source":"hub","edited":false,"deleted":false,"original":null,
         "uncalibrated":true}}
        """
        let session = try NetworkHub.sessionReply(status: 200, data: Data(json.utf8), as: WireSessionForTest.self).session
        #expect(session.id == 12)
        #expect(session.who == .left)
        #expect(session.kind == .night)
        #expect(session.date == "2026-12-09")
        #expect(session.bedIn == Date(timeIntervalSince1970: 1_796_770_800))
        #expect(session.bedOut == Date(timeIntervalSince1970: 1_796_799_600))
        #expect(session.minutesInBed == 456)
        #expect(session.exits == 1)
        #expect(session.exitMs == 480_000)
        #expect(!session.dataGap)
        #expect(session.stretches.count == 2)
        #expect(session.stretches[1][0] == Date(timeIntervalSince1970: 1_796_782_680))
        #expect(session.summary?.hr?.avg == 58.3)
        #expect(session.summary?.bedTemp?.coverage == 1)
        #expect(session.summary?.windows == 2742)
        #expect(!session.isImported)
        #expect(!session.edited)
        #expect(!session.deleted)
        #expect(session.original == nil)
    }

    @Test func readsAnEditedImportedSession() throws {
        let json = """
        {"id":3,"who":"bed","kind":"nap","date":"2026-12-09","inMs":1796770800000,"outMs":1796781600000,
         "inBedMs":10800000,"exits":0,"exitMs":0,"unknownMs":60000,"dataGap":true,"stretches":[],
         "summary":{"hr":null,"br":null,"hrv":null,"bedTemp":null,"windows":0},
         "source":"free-sleep","edited":true,"deleted":true,
         "original":{"kind":"night","inMs":1796770800000,"outMs":1796799600000},"uncalibrated":true}
        """
        let session = try HubJSON.decoder.decode(SleepSession.self, from: Data(json.utf8))
        #expect(session.who == .bed)
        #expect(session.kind == .nap)
        #expect(session.dataGap)
        #expect(session.isImported)
        #expect(session.edited)
        #expect(session.deleted)
        #expect(session.summary?.hr == nil)
        #expect(session.original == SleepSession.Original(
            kind: .night, bedIn: Date(timeIntervalSince1970: 1_796_770_800), bedOut: Date(timeIntervalSince1970: 1_796_799_600)
        ))
    }

    /// A hub from before hand edits sends no `edited`, `deleted` or `original`.
    @Test func readsASessionFromAnOlderHub() throws {
        let json = #"{"id":1,"who":"right","kind":"night","date":"2026-12-09","inMs":1796770800000,"outMs":1796799600000,"inBedMs":28800000,"exits":0,"exitMs":0,"unknownMs":0,"dataGap":false,"summary":null,"uncalibrated":true}"#
        let session = try HubJSON.decoder.decode(SleepSession.self, from: Data(json.utf8))
        #expect(session.source == "hub")
        #expect(session.stretches.isEmpty)
        #expect(!session.edited)
        #expect(!session.deleted)
    }

    @Test func readsTheSessionSettings() throws {
        let json = """
        {"settings":{"shortestMinutes":15,"nightMinutes":180,"longExitMinutes":120,
                     "onChange":"forwardOnly"},
         "bedMode":"auto","bedModeInUse":"twoSleepers",
         "rebuild":{"running":false,"retentionDays":30,
                    "last":{"reason":"settings","atMs":1796853600000,
                            "fromMs":1794261600000,"toMs":1796853600000,
                            "added":1,"changed":2,"removed":0,"unchanged":41,
                            "protected":1,"error":null}}}
        """
        let state = try NetworkHub.sessionReply(status: 200, data: Data(json.utf8), as: SessionSettingsState.self)
        #expect(state.settings == SessionSettings(shortestMinutes: 15, nightMinutes: 180, longExitMinutes: 120, onChange: .forwardOnly))
        #expect(state.bedMode == .auto)
        #expect(state.bedModeInUse == .twoSleepers)
        #expect(state.rebuild == SessionRebuild(running: false, retentionDays: 30, last: SessionRebuild.Run(
            reason: "settings", at: Date(timeIntervalSince1970: 1_796_853_600),
            from: Date(timeIntervalSince1970: 1_794_261_600), to: Date(timeIntervalSince1970: 1_796_853_600),
            added: 1, changed: 2, removed: 0, unchanged: 41, protected: 1
        )))
    }

    /// A started rebuild answers 202; before the first one, `last` is null.
    @Test func readsARunningRebuild() throws {
        let json = #"{"settings":{"shortestMinutes":20,"nightMinutes":240,"longExitMinutes":90,"onChange":"rebuild"},"bedMode":"leftOnly","bedModeInUse":"leftOnly","rebuild":{"running":true,"retentionDays":30,"last":null}}"#
        let state = try NetworkHub.sessionReply(status: 202, data: Data(json.utf8), as: SessionSettingsState.self)
        #expect(state.settings.onChange == .rebuild)
        #expect(state.bedMode == .mode(.leftOnly))
        #expect(state.rebuild.running)
        #expect(state.rebuild.last == nil)
    }

    @Test func mapsTheSessionRoutesErrors() {
        // A hub from before these routes: `settings` is no session id, and it takes no PATCH.
        #expect(throws: HubError.notFound("that; it may need a newer hub")) {
            try NetworkHub.sessionReply(status: 404, data: Data(#"{"error":"no such session"}"#.utf8), as: SessionSettingsState.self)
        }
        #expect(throws: HubError.notFound("that; it may need a newer hub")) {
            try NetworkHub.sessionReply(status: 405, data: Data(#"{"error":"method not allowed"}"#.utf8), as: SessionSettingsState.self)
        }
        #expect(throws: HubError.rejected("another session covers part of that time")) {
            try NetworkHub.sessionReply(status: 409, data: Data(#"{"error":"another session covers part of that time"}"#.utf8), as: SessionSettingsState.self)
        }
        #expect(throws: HubError.rejected("night cutoff can't be shorter than the shortest session")) {
            try NetworkHub.sessionReply(status: 400, data: Data(#"{"error":"night cutoff can't be shorter than the shortest session"}"#.utf8), as: SessionSettingsState.self)
        }
        #expect(throws: HubError.unauthorized) {
            try NetworkHub.sessionReply(status: 401, data: Data(), as: SessionSettingsState.self)
        }
        #expect(throws: HubError.self) {
            try NetworkHub.sessionReply(status: 200, data: Data("{}".utf8), as: SessionSettingsState.self)
        }
    }

    // MARK: What the app sends

    @Test func anEditSendsOnlyWhatChanges() throws {
        let flip = try object(JSONEncoder().encode(SessionEdit(kind: .nap)))
        #expect(flip.count == 1)
        #expect(flip["kind"] as? String == "nap")

        // Whole milliseconds, also from a time with a fraction.
        let times = try JSONEncoder().encode(SessionEdit(bedIn: Date(timeIntervalSince1970: 1_796_770_800.0004), bedOut: Date(timeIntervalSince1970: 1_796_799_600)))
        let text = try #require(String(data: times, encoding: .utf8))
        #expect(text.contains(#""inMs":1796770800000"#))
        #expect(text.contains(#""outMs":1796799600000"#))
        #expect(try object(times).count == 2)

        let back = try object(JSONEncoder().encode(SessionEdit(deleted: false)))
        #expect(back.count == 1)
        #expect(back["deleted"] as? Bool == false)
    }

    @Test func aSettingsChangeSendsOnlyWhatChanges() throws {
        // As in docs/API.md: {"nightMinutes":240,"bedMode":"leftOnly"}.
        let change = SessionSettingsChange(nightMinutes: 240, bedMode: .mode(.leftOnly))
        let sent = try object(JSONEncoder().encode(change))
        #expect(sent.count == 2)
        #expect(sent["nightMinutes"] as? Int == 240)
        #expect(sent["bedMode"] as? String == "leftOnly")
        #expect(change.changesRules)

        let auto = try object(JSONEncoder().encode(SessionSettingsChange(onChange: .rebuild, bedMode: .auto)))
        #expect(auto.count == 2)
        #expect(auto["onChange"] as? String == "rebuild")
        #expect(auto["bedMode"] as? String == "auto")
        #expect(!SessionSettingsChange(onChange: .rebuild, bedMode: .auto).changesRules)
    }

    @Test func aProfileSeesItsSideAndTheWholeBed() {
        #expect(SleepSession.Who.left.belongs(to: .left))
        #expect(!SleepSession.Who.right.belongs(to: .left))
        #expect(SleepSession.Who.bed.belongs(to: .right))
        #expect(SleepSession.Who.left.belongs(to: .both))
        #expect(SleepSession.Who.right.belongs(to: .both))
    }

    // MARK: The demo bed

    /// A demo bed on Monday 7 December at 20:00 UTC, and its left sessions, newest first.
    private func demo() -> (DemoSessions, [SleepSession]) {
        let demo = DemoSessions(now: date(7, 20), calendar: utc)
        return (demo, demo.list(for: .left, includingDeleted: true, limit: 100))
    }

    @Test func theDemoBedHasNightsAndNaps() throws {
        let (demo, left) = demo()
        #expect(left.filter { $0.kind == .night }.count == 14)
        #expect(left.contains { $0.kind == .nap })
        #expect(left == left.sorted { $0.bedOut > $1.bedOut })
        #expect(Set(demo.list(for: nil, includingDeleted: true, limit: 500).map(\.id)).count == demo.sessions.count, "ids are unique")
        for session in left {
            #expect(session.stretches.count == session.exits + 1)
            #expect(session.inBedMs + session.exitMs == SessionEdit.milliseconds(session.bedOut) - SessionEdit.milliseconds(session.bedIn))
            #expect(session.date == DemoSessions.wakeDate(session.bedOut, calendar: utc))
        }
        // The Sleep screen's nights are the sessions that count as nights; naps come too.
        #expect(demo.nights(for: .left).filter { !$0.isNap }.count == 14)
        #expect(demo.list(for: .left, includingDeleted: false, limit: 3).count == 3)
    }

    @Test func flippingKeepsTheOriginal() throws {
        var (demo, left) = demo()
        let night = try #require(left.first { $0.kind == .night })
        let nap = try demo.edit(id: night.id, SessionEdit(kind: .nap))
        #expect(nap.kind == .nap)
        #expect(nap.edited)
        #expect(nap.original == SleepSession.Original(kind: .night, bedIn: night.bedIn, bedOut: night.bedOut))
        #expect(demo.nights(for: .left).filter { !$0.isNap }.count == 13)
        // A second edit keeps the first original.
        let again = try demo.edit(id: night.id, SessionEdit(bedOut: night.bedOut.addingTimeInterval(-600)))
        #expect(again.original == nap.original)
        // Naming the kind it already has is no edit.
        let other = try #require(left.last { $0.kind == .night })
        #expect(try !demo.edit(id: other.id, SessionEdit(kind: .night)).edited)
    }

    @Test func newTimesCutAndStretchTheStretches() throws {
        var (demo, left) = demo()
        let night = try #require(left.first { $0.kind == .night && $0.exits > 0 })
        let firstOut = night.stretches[0][1]
        // In an hour earlier, out before the first exit: one stretch is left.
        let moved = try demo.edit(id: night.id, SessionEdit(bedIn: night.bedIn.addingTimeInterval(-3600), bedOut: firstOut.addingTimeInterval(-60)))
        #expect(moved.bedIn == night.bedIn.addingTimeInterval(-3600))
        #expect(moved.stretches == [[moved.bedIn, moved.bedOut]])
        #expect(moved.exits == 0)
        #expect(moved.exitMs == 0)
        #expect(moved.inBedMs == SessionEdit.milliseconds(moved.bedOut) - SessionEdit.milliseconds(moved.bedIn))
        #expect(moved.kind == .night, "the kind changes only when the edit names one")
        #expect(moved.edited)
    }

    @Test func badTimesAreRefused() throws {
        var (demo, left) = demo()
        let nights = left.filter { $0.kind == .night }
        let night = nights[1], later = nights[0]
        #expect(throws: HubError.rejected("outMs must be after inMs")) {
            try demo.edit(id: night.id, SessionEdit(bedOut: night.bedIn))
        }
        #expect(throws: HubError.rejected("a session can be at most 36 h long")) {
            try demo.edit(id: night.id, SessionEdit(bedIn: night.bedOut.addingTimeInterval(-37 * 3600)))
        }
        #expect(throws: HubError.rejected("another session covers part of that time")) {
            try demo.edit(id: night.id, SessionEdit(bedOut: later.bedIn.addingTimeInterval(60)))
        }
        #expect(throws: HubError.notFound("that session")) { try demo.edit(id: -1, SessionEdit(kind: .nap)) }
        #expect(throws: HubError.self) { try demo.edit(id: night.id, SessionEdit()) }
        #expect(demo.list(for: .left, includingDeleted: true, limit: 100) == left, "a refused edit changes nothing")
    }

    @Test func deletedSessionsComeBack() throws {
        var (demo, left) = demo()
        let nights = left.filter { $0.kind == .night }
        // Two nights in a row with no nap between them.
        let index = try #require(nights.indices.dropLast().first { i in
            !left.contains { $0.kind == .nap && $0.bedIn > nights[i + 1].bedOut && $0.bedOut < nights[i].bedIn }
        })
        let night = nights[index + 1], later = nights[index]
        let gone = try demo.edit(id: night.id, SessionEdit(deleted: true))
        #expect(gone.deleted)
        #expect(!gone.edited, "deleting is not an edit of kind or times")
        #expect(!demo.list(for: .left, includingDeleted: false, limit: 100).contains { $0.id == night.id })
        #expect(demo.list(for: .left, includingDeleted: true, limit: 100).contains { $0.id == night.id })
        #expect(demo.nights(for: .left).filter { !$0.isNap }.count == 13)
        // Deleted takes no other edit, and can't be deleted twice.
        #expect(throws: HubError.self) { try demo.edit(id: night.id, SessionEdit(kind: .nap)) }
        #expect(throws: HubError.self) { try demo.edit(id: night.id, SessionEdit(deleted: true)) }
        // Another session takes its time: no way back until that one moves.
        _ = try demo.edit(id: later.id, SessionEdit(bedIn: night.bedOut.addingTimeInterval(-600)))
        #expect(throws: HubError.rejected("another session covers part of that time")) {
            try demo.edit(id: night.id, SessionEdit(deleted: false))
        }
        _ = try demo.edit(id: later.id, SessionEdit(bedIn: later.bedIn))
        #expect(try !demo.edit(id: night.id, SessionEdit(deleted: false)).deleted)
        #expect(demo.nights(for: .left).filter { !$0.isNap }.count == 14)
    }

    @Test func settingsAreCheckedLikeTheHubs() throws {
        var (demo, _) = demo()
        let now = date(7, 20)
        #expect(demo.status(now: now).settings == SessionSettings())
        let state = try demo.change(SessionSettingsChange(nightMinutes: 240, bedMode: .mode(.leftOnly)), now: now)
        #expect(state.settings == SessionSettings(nightMinutes: 240))
        #expect(state.bedMode == .mode(.leftOnly))
        #expect(state.bedModeInUse == .leftOnly)
        #expect(!state.rebuild.running, "forward only: a new rule rebuilds nothing")
        #expect(try demo.change(SessionSettingsChange(bedMode: .auto), now: now).bedModeInUse == .twoSleepers)
        #expect(throws: HubError.rejected("night cutoff can't be shorter than the shortest session")) {
            try demo.change(SessionSettingsChange(shortestMinutes: 300), now: now)
        }
        #expect(throws: HubError.rejected("long-exit limit must be 15 min to 12 h")) {
            try demo.change(SessionSettingsChange(longExitMinutes: 10), now: now)
        }
        #expect(demo.status(now: now).settings == SessionSettings(nightMinutes: 240), "a refused change changes nothing")
        // Changing only what happens on a change rebuilds nothing.
        #expect(try !demo.change(SessionSettingsChange(onChange: .rebuild), now: now).rebuild.running)
    }

    @Test func aRebuildFollowsTheRulesAndKeepsHandEdits() throws {
        var (demo, left) = demo()
        let now = date(7, 20)
        let nights = left.filter { $0.kind == .night }
        // One night flipped by hand, one deleted: both are protected.
        _ = try demo.edit(id: nights[0].id, SessionEdit(kind: .nap))
        _ = try demo.edit(id: nights[1].id, SessionEdit(deleted: true))
        let before = demo.status(now: now).rebuild.last
        #expect(before?.reason == "hindsight")

        // No night is 10 hours long, so every other one becomes a nap.
        let started = try demo.change(SessionSettingsChange(nightMinutes: 600, onChange: .rebuild), now: now)
        #expect(started.rebuild.running)
        #expect(started.rebuild.last == before, "the last one stays until this one ends")
        #expect(throws: HubError.rejected("a rebuild is already running")) { try demo.rebuild(now: now.addingTimeInterval(1)) }

        let done = demo.status(now: now.addingTimeInterval(DemoSessions.rebuildSeconds))
        #expect(!done.rebuild.running)
        let run = try #require(done.rebuild.last)
        #expect(run.reason == "settings")
        #expect(run.at == now)
        #expect(run.protected == 2)
        #expect(run.changed == 26, "the 12 other left nights and the 14 right ones")
        #expect(run.added == 0)
        #expect(run.removed == 0)
        let after = demo.list(for: .left, includingDeleted: true, limit: 100)
        #expect(after.filter { $0.kind == .night }.map(\.id) == [nights[1].id], "only the deleted one is still a night")
        #expect(after.first { $0.id == nights[0].id }?.edited == true)

        // Back to 3 hours by hand: the same ones are nights again; naps under 30 min go.
        let later = now.addingTimeInterval(60)
        _ = try demo.change(SessionSettingsChange(shortestMinutes: 30, nightMinutes: 180), now: later)
        let again = try #require(demo.status(now: later.addingTimeInterval(DemoSessions.rebuildSeconds)).rebuild.last)
        #expect(again.changed == 26)
        #expect(!demo.sessions.contains { !$0.edited && !$0.deleted && $0.minutesInBed < 30 })

        // By hand, with nothing new to find.
        let manual = try demo.rebuild(now: later.addingTimeInterval(10))
        #expect(manual.rebuild.running)
        let last = try #require(demo.status(now: later.addingTimeInterval(20)).rebuild.last)
        #expect(last.reason == "manual")
        #expect(last.changed == 0)
        #expect(last.protected == 2)
    }

    @Test func theDemoHubServesSessions() async throws {
        let hub = SimulatedHub(calendar: utc)
        let left = await hub.sessions(for: .left)
        let night = try #require(left.first { $0.kind == .night })
        let count = await hub.nights(for: .left).count
        #expect(try await hub.deleteSession(id: night.id).deleted)
        #expect(await hub.nights(for: .left).count == count - 1)
        #expect(await hub.sessions(for: .left).count == left.count - 1)
        #expect(await hub.sessions(for: .left, includingDeleted: true).count == left.count)
        #expect(try await !hub.editSession(id: night.id, SessionEdit(deleted: false)).deleted)
        #expect(await hub.nights(for: .left).count == count)
        #expect(try await hub.setSessionSettings(SessionSettingsChange(longExitMinutes: 90)).settings.longExitMinutes == 90)
        #expect(try await hub.rebuildSessions().rebuild.running)
        #expect(await hub.sessionSettings().settings.longExitMinutes == 90)
    }
}

private struct WireSessionForTest: Decodable {
    var session: SleepSession
}
