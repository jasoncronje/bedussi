import Foundation
import Testing
@testable import BedussiKit

struct NightStartTests {
    private func applied(_ json: String) throws -> HubSnapshot {
        var snapshot = HubSnapshot.demo
        snapshot.nightStart = nil
        try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &snapshot)
        return snapshot
    }

    @Test func theCommandSendsTheMode() throws {
        let wire = try #require(WireCommand(.setNightStart(.on)))
        let sent = try JSONSerialization.jsonObject(with: JSONEncoder().encode(wire)) as? [String: AnyHashable]
        #expect(sent == ["type": "setNightStart", "mode": "on"])
    }

    @Test func stateFromTheHub() throws {
        // An older hub serves none, which hides the switch and the line.
        let old = try applied("{}")
        #expect(old.nightStart == nil)
        #expect(old.runningStages == nil)

        // docs/API.md's example.
        let id = "F2050CF0-A146-483D-84A6-A8C351F752BF"
        let snapshot = try applied("""
            {"nightStart": {"mode": "on", "earlyStarts": [
              {"profileId": "\(id)", "bedtimeMs": 1796877000000, "startMs": 1796875220906, "reason": "turnedOn"},
              {"profileId": "\(id)", "bedtimeMs": 1, "startMs": 1, "reason": "somethingNew"}]},
             "profileStages": [{"stage": "night", "profileId": "\(id)", "profileName": "Alex"}, null]}
            """)
        #expect(snapshot.nightStart == NightStart(mode: .on, earlyStarts: [
            .init(profileID: UUID(uuidString: id)!, bedtime: Date(timeIntervalSince1970: 1_796_877_000), start: Date(timeIntervalSince1970: 1_796_875_220.906), reason: .turnedOn),
        ]))
        #expect(snapshot.runningStages == [RunningStage(stage: .night, profileID: UUID(uuidString: id)!), nil])

        // A mode this app doesn't know reads as shadow.
        #expect(try applied(#"{"nightStart": {"mode": "later", "earlyStarts": []}}"#).nightStart == NightStart())
    }

    @Test func theEarlyStartOfTonight() throws {
        let calendar = Calendar(identifier: .gregorian)
        var profile = try #require(HubSnapshot.demo.profiles.first)
        profile.bedtimeRoutines = [BedtimeRoutine(weekdays: Set(Weekday.allCases))]
        let day = try #require(calendar.date(from: DateComponents(year: 2026, month: 12, day: 9, hour: 12)))
        let bedtime = TimeOfDay(hour: 22).date(on: day, calendar: calendar)
        let start = bedtime.addingTimeInterval(-90 * 60)
        let early = NightStart.EarlyStart(profileID: profile.id, bedtime: bedtime, start: start, reason: .inBed)
        let other = NightStart.EarlyStart(profileID: UUID(), bedtime: bedtime, start: start, reason: .inBed)
        let setting = NightStart(mode: .on, earlyStarts: [other, early])

        // Before the lead-in, after the start: the clock sees no night yet.
        #expect(setting.earlyStart(of: profile, at: start.addingTimeInterval(60), calendar: calendar) == early)
        // During the night it replaced.
        #expect(setting.earlyStart(of: profile, at: bedtime.addingTimeInterval(3 * 3600), calendar: calendar) == early)
        // Before it started, and the next evening's night.
        #expect(setting.earlyStart(of: profile, at: start.addingTimeInterval(-60), calendar: calendar) == nil)
        #expect(setting.earlyStart(of: profile, at: bedtime.addingTimeInterval(86_400 - 600), calendar: calendar) == nil)
    }

    @Test func thePhaseIsTheHubsWhenItServesOne() throws {
        let calendar = Calendar(identifier: .gregorian)
        var snapshot = HubSnapshot.demo
        var profile = try #require(snapshot.profiles.first)
        profile.zone = .left
        profile.bedtimeRoutines = [BedtimeRoutine(weekdays: Set(Weekday.allCases))]
        let day = try #require(calendar.date(from: DateComponents(year: 2026, month: 12, day: 9, hour: 12)))
        // Two hours after bedtime: the clock says Night.
        let late = TimeOfDay(hour: 22).date(on: day, calendar: calendar).addingTimeInterval(2 * 3600)
        let clock = profile.target(at: late, calendar: calendar)?.phase
        #expect(snapshot.phase(of: profile, at: late, calendar: calendar) == clock)

        // Follow sleep holds Bedtime on the hub: the app shows that.
        snapshot.runningStages = [RunningStage(stage: .bedtime, profileID: profile.id), nil]
        #expect(snapshot.phase(of: profile, at: late, calendar: calendar) == .bedtime)
        // An alarm keeps the clock's phase; another profile or nothing running shows none.
        snapshot.runningStages = [RunningStage(stage: .alarm, profileID: profile.id), nil]
        #expect(snapshot.phase(of: profile, at: late, calendar: calendar) == clock)
        snapshot.runningStages = [RunningStage(stage: .night, profileID: UUID()), nil]
        #expect(snapshot.phase(of: profile, at: late, calendar: calendar) == nil)
        snapshot.runningStages = [nil, nil]
        #expect(snapshot.phase(of: profile, at: late, calendar: calendar) == nil)
    }

    @Test func theDemoBedStoresTheMode() async throws {
        let hub = SimulatedHub(initial: .demo)
        #expect(await hub.snapshot.nightStart == NightStart(mode: .on))
        try await hub.apply(.setNightStart(.shadow), now: .now)
        #expect(await hub.snapshot.nightStart == NightStart(mode: .shadow))
    }
}
