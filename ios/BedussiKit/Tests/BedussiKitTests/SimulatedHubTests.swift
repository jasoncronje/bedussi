import Foundation
import Testing
@testable import BedussiKit

@Suite struct SimulatedHubTests {
    /// A hub with one profile on the left and one on the right, started on Monday at noon.
    private func makeHub(_ edit: (inout Profile) -> Void = { _ in }) async throws -> (SimulatedHub, Profile) {
        let hub = SimulatedHub(calendar: utc, now: date(7, 12))
        var profile = try #require(await hub.snapshot.profiles.first)
        profile.bedtimeRoutines = [BedtimeRoutine(weekdays: Set(Weekday.allCases))]
        profile.night = NightPlan(bedtime: TimeOfDay(hour: 22), bedtimeLevel: 0, nightLevel: -50, dawnLevel: 0)
        profile.alarms = [Alarm(time: TimeOfDay(hour: 6, minute: 30), thermalWakeMinutes: 30, thermalWakeLevel: 40, soundID: "chimes")]
        edit(&profile)
        try await hub.apply(.saveProfile(profile), now: date(7, 12))
        return (hub, try #require(await hub.snapshot.profile(profile.id)))
    }

    @Test func tapActionsAreStoredPerSide() async throws {
        let (hub, _) = try await makeHub()
        #expect(await hub.snapshot.taps == TapSettings())
        try await hub.apply(.setTapAction(.right, .triple, .warmer(steps: 12)), now: date(7, 12))
        try await hub.apply(.setTapAction(.right, .double, nil), now: date(7, 12))
        let taps = try #require(await hub.snapshot.taps)
        #expect(taps.right == SideTaps(double: nil, triple: .warmer(steps: 10)))
        #expect(taps.left == SideTaps())
    }

    @Test func dailyPrimeIsStored() async throws {
        let (hub, _) = try await makeHub()
        let before = try #require(await hub.snapshot.dailyPrime)
        try await hub.apply(.setDailyPrime(enabled: false, time: TimeOfDay(hour: 11, minute: 30)), now: date(7, 12))
        // The setting changes; the last result stays.
        #expect(await hub.snapshot.dailyPrime == DailyPrime(enabled: false, time: TimeOfDay(hour: 11, minute: 30), last: before.last))
        #expect(await hub.snapshot.isPriming == false)
    }

    @Test func profileTapsSaveWithTheProfile() async throws {
        var (hub, profile) = try await makeHub()
        #expect(profile.taps == SideTaps())
        profile.taps = SideTaps(double: nil, triple: .cooler(steps: 20))
        try await hub.apply(.saveProfile(profile), now: date(7, 12))
        #expect(await hub.snapshot.profile(profile.id)?.taps == SideTaps(double: nil, triple: .cooler(steps: 10)))
        // A save without taps (an older app) keeps them.
        profile = try #require(await hub.snapshot.profile(profile.id))
        profile.taps = nil
        try await hub.apply(.saveProfile(profile), now: date(7, 12))
        #expect(await hub.snapshot.profile(profile.id)?.taps?.triple == .cooler(steps: 10))
    }

    @Test func customTonesAreAddedRenamedAndRemoved() async throws {
        let (hub, _) = try await makeHub()
        let tone = try await hub.addTone(Data([1, 2, 3]), name: "Birds")
        #expect(tone.isCustom)
        #expect(await hub.snapshot.customTones.map(\.name) == ["Birds"])
        #expect(await hub.snapshot.alarmSounds.allSatisfy { !$0.isCustom })
        try await hub.renameTone(id: tone.id, name: "Birdsong")
        #expect(await hub.snapshot.soundName(tone.id) == "Birdsong")
        try await hub.removeTone(id: tone.id)
        #expect(await hub.snapshot.customTones.isEmpty)
        await #expect(throws: HubError.self) { try await hub.renameTone(id: "awaken", name: "x") }
        await #expect(throws: HubError.self) { try await hub.addTone(Data(), name: "x") }
    }

    @Test func levelIsClampedToTheLimits() async throws {
        let (hub, _) = try await makeHub()
        try await hub.apply(.setLevel(.left, level: 500), now: date(7, 12))
        #expect(await hub.snapshot.left.targetLevel == 100)
    }

    @Test func manualRestartDuringLeadInUsesTheScheduleOverride() async throws {
        let (hub, profile) = try await makeHub { profile in
            profile.night.bedtimeLevel = -20
            profile.bedtimeRoutines[0].bedtimeLevel = 10
        }
        await hub.tick(at: date(7, 21, 30))
        try await hub.apply(.setPower(.left, isOn: false), now: date(7, 21, 38))
        let restart = date(7, 21, 41)
        let commands = HubCommand.powerOn(profile, phase: profile.target(at: restart, calendar: utc)?.phase)
        #expect(commands == [.setPower(.left, isOn: true)])
        for command in commands {
            try await hub.apply(command, now: restart)
        }
        #expect(await hub.snapshot.left.targetLevel == 10)
        #expect(profile.startLevel(at: date(7, 22, 10), calendar: utc) == 10)
        #expect(profile.night.bedtimeLevel == -20)
    }

    @Test func nightTurnsTheSideOnAndOff() async throws {
        let (hub, _) = try await makeHub()
        await hub.tick(at: date(7, 21, 45))
        #expect(await hub.snapshot.left.isOn)
        #expect(await hub.snapshot.left.targetLevel == 0)
        await hub.tick(at: date(7, 23, 30))
        #expect(await hub.snapshot.left.targetLevel == -50)
        await hub.tick(at: date(8, 7, 30))
        #expect(await hub.snapshot.left.isOn == false)
    }

    @Test func aManualChangeHoldsUntilTheNextPhase() async throws {
        let (hub, _) = try await makeHub()
        await hub.tick(at: date(7, 23, 30))
        try await hub.apply(.setLevel(.left, level: -30), now: date(7, 23, 31))
        await hub.tick(at: date(7, 23, 40))
        #expect(await hub.snapshot.left.targetLevel == -30)
        await hub.tick(at: date(8, 3, 30))
        #expect(await hub.snapshot.left.targetLevel == 0)
    }

    @Test func alarmWarmsThenRingsThenSnoozes() async throws {
        let (hub, profile) = try await makeHub()
        let id = try #require(profile.alarms.first?.id)
        await hub.tick(at: date(8, 5, 59))
        await hub.tick(at: date(8, 6, 5))
        #expect(await hub.snapshot.left.targetLevel == 40)
        await hub.tick(at: date(8, 6, 30))
        #expect(await hub.snapshot.activeAlarms.first?.isRinging == true)
        #expect(await hub.snapshot.speaker.playingID == "chimes")
        try await hub.apply(.snoozeAlarm(id: id), now: date(8, 6, 31))
        #expect(await hub.snapshot.activeAlarms.first?.isRinging == false)
        await hub.tick(at: date(8, 6, 40))
        #expect(await hub.snapshot.activeAlarms.first?.isRinging == true)
        try await hub.apply(.stopAlarm(id: id), now: date(8, 6, 41))
        #expect(await hub.snapshot.activeAlarms.isEmpty)
        #expect(await hub.snapshot.speaker.playingID == nil)
    }

    @Test func previewPlaysUntilStopped() async throws {
        let (hub, profile) = try await makeHub()
        var alarm = try #require(profile.alarms.first)
        alarm.soundID = "ocean"
        try await hub.apply(.previewAlarm(alarm, zone: .left), now: date(8, 1))
        #expect(await hub.snapshot.speaker.playingID == "ocean")
        #expect(await hub.snapshot.activeAlarms.isEmpty)
        await hub.tick(at: date(8, 1, 0, second: 60))
        #expect(await hub.snapshot.speaker.playingID == "ocean")
        try await hub.apply(.stopPreview, now: date(8, 1, 1))
        #expect(await hub.snapshot.speaker.playingID == nil)
        alarm.vibrates = false
        alarm.soundID = nil
        await #expect(throws: HubError.self) { try await hub.apply(.previewAlarm(alarm, zone: .left), now: date(8, 1, 1)) }
    }

    @Test func bedtimeMovesTheBaseAndStartsAudio() async throws {
        let (hub, _) = try await makeHub { profile in
            profile.bedtimeRoutines[0].audio = .init(soundID: "rain", minutes: 30)
            profile.bedtimeRoutines[0].basePresetID = BasePreset.builtIn[1].id
        }
        let sleep = try #require(await hub.snapshot.presets.first { $0.name == "Sleep" })
        await hub.tick(at: date(7, 21, 59))
        #expect(await hub.snapshot.speaker.playingID == nil)
        await hub.tick(at: date(7, 22))
        #expect(await hub.snapshot.base.targetHead == sleep.head)
        #expect(await hub.snapshot.speaker.playingID == "rain")
        await hub.tick(at: date(7, 22, 31))
        #expect(await hub.snapshot.speaker.playingID == nil)
    }

    @Test func stoppingTheAlarmFlattensTheBase() async throws {
        let (hub, profile) = try await makeHub()
        let id = try #require(profile.alarms.first?.id)
        try await hub.apply(.moveBase(head: 20, feet: 5), now: date(8, 6))
        await hub.tick(at: date(8, 6, 29))
        await hub.tick(at: date(8, 6, 30))
        try await hub.apply(.stopAlarm(id: id), now: date(8, 6, 31))
        #expect(await hub.snapshot.base.targetHead == 0)
    }

    @Test func oneActiveProfilePerSide() async throws {
        let (hub, initial) = try await makeHub()
        let partner = try #require(await hub.snapshot.profiles.last)
        var profile = initial
        profile.zone = .both
        await #expect(throws: HubError.self) { try await hub.apply(.saveProfile(profile), now: date(7, 12)) }
        #expect(await hub.snapshot.profiles.first?.zone == .left, "a refused save changes nothing")
        var away = partner
        away.isAway = true
        try await hub.apply(.saveProfile(away), now: date(7, 12))
        await #expect(throws: HubError.self) { try await hub.apply(.saveProfile(profile), now: date(7, 12)) }
        away = try #require(await hub.snapshot.profile(away.id))
        away.isPaused = true
        try await hub.apply(.saveProfile(away), now: date(7, 12))
        try await hub.apply(.saveProfile(profile), now: date(7, 12))
        #expect(await hub.snapshot.profileConflicts.isEmpty)
        // Resuming the partner now would share the right side: refused, and
        // nobody is paused or resumed by the hub.
        away = try #require(await hub.snapshot.profile(away.id))
        away.isPaused = false
        await #expect(throws: HubError.self) { try await hub.apply(.saveProfile(away), now: date(7, 12)) }
        #expect(await hub.snapshot.profiles.last?.isPaused == true)
        #expect(await hub.snapshot.blockers(for: away).map(\.id) == [profile.id])
    }

    @Test func claimRequiresEveryCurrentOwnerAndCommitsBothSidesTogether() async throws {
        let (hub, _) = try await makeHub()
        let owners = await hub.snapshot.profiles
        let draft = Profile(name: "Guest", zone: .both)
        let confirmed = try HubCommand.claim(draft, pausing: owners, isNew: true)
        var changed = owners[1]
        changed.isAway.toggle()
        try await hub.send(.saveProfile(changed))
        let current = await hub.snapshot
        let incomplete = try HubCommand.claim(draft, pausing: [owners[0]], isNew: true)
        let duplicate = try HubCommand.claim(draft, pausing: [owners[0], owners[0]], isNew: true)
        for invalid in [confirmed, incomplete, duplicate] {
            await #expect(throws: HubError.self) { try await hub.send(invalid) }
            #expect(await hub.snapshot == current)
        }

        try await hub.send(.claim(draft, pausing: current.profiles, isNew: true))
        let result = await hub.snapshot
        #expect(result.profiles.filter { !$0.isPaused }.map(\.id) == [draft.id])
        #expect(result.profile(draft.id)?.revision != nil)
        for owner in current.profiles {
            let paused = try #require(result.profile(owner.id))
            #expect(paused.isPaused)
            #expect(paused.revision != owner.revision)
            #expect(paused.isAway == owner.isAway)
        }
    }

    @Test func staleTargetCannotOverwriteEditsOrPauseAnotherOwner() async throws {
        let (hub, original) = try await makeHub()
        var newer = original
        newer.name = "Updated"
        try await hub.send(.saveProfile(newer))
        let current = await hub.snapshot
        var stale = original
        stale.zone = .both
        let claim = try HubCommand.claim(stale, pausing: current.blockers(for: stale))
        await #expect(throws: HubError.self) { try await hub.send(claim) }
        await #expect(throws: HubError.self) { try await hub.send(.saveProfile(original)) }
        #expect(await hub.snapshot == current)
    }

    @Test func conflictRule() {
        let both = Profile(name: "A", zone: .both)
        let right = Profile(name: "B", zone: .right)
        let left = Profile(name: "C", zone: .left)
        #expect(both.conflicts(with: right) && right.conflicts(with: both))
        #expect(both.sharedZone(with: right) == .right)
        #expect(!left.conflicts(with: right))
        #expect(!both.conflicts(with: Profile(name: "D", zone: .right, isPaused: true)))
        #expect(both.conflicts(with: Profile(name: "E", zone: .left, isAway: true)), "Away keeps the side")
        let snapshot = HubSnapshot(hubName: "Hub", hubVersion: "1", profiles: [left, Profile(name: "F", zone: .left), right])
        #expect(snapshot.profileConflicts.map(\.zone) == [.left])
        #expect(HubSnapshot.conflictMessage(both, blockedBy: right) == "B is already on the right side. Pause B first, or pick another side for A.")
    }

    @Test func awayStopsTheNightAndTheAlarm() async throws {
        let (hub, _) = try await makeHub { $0.isAway = true }
        await hub.tick(at: date(7, 23, 30))
        #expect(await hub.snapshot.left.isOn == false)
        await hub.tick(at: date(8, 6, 30))
        #expect(await hub.snapshot.activeAlarms.isEmpty)
    }

    @Test func coolFastRunsColdThenHandsBack() async throws {
        let (hub, _) = try await makeHub()
        try await hub.apply(.coolFast(.left, minutes: 30), now: date(7, 15))
        #expect(await hub.snapshot.left.targetLevel == -100)
        await hub.tick(at: date(7, 15, 31))
        #expect(await hub.snapshot.left.isOn == false)
        #expect(await hub.snapshot.left.coolFastUntil == nil)
    }

    @Test func napEndsWithAnAlarm() async throws {
        let (hub, profile) = try await makeHub()
        try await hub.apply(.startNap(profileID: profile.id, minutes: 20), now: date(7, 14))
        #expect(await hub.snapshot.left.isOn)
        await hub.tick(at: date(7, 14, 20))
        #expect(await hub.snapshot.activeAlarms.first?.isNap == true)
        #expect(await hub.snapshot.left.isOn == false)
    }

    @Test func theLastProfileCannotBeDeleted() async throws {
        let (hub, profile) = try await makeHub()
        let other = try #require(await hub.snapshot.profiles.last)
        try await hub.apply(.deleteProfile(id: other.id), now: date(7, 12))
        await #expect(throws: HubError.self) {
            try await hub.apply(.deleteProfile(id: profile.id), now: date(7, 12))
        }
    }

    @Test func stateSurvivesARestart() async throws {
        let url = FileManager.default.temporaryDirectory.appending(path: "bedussi-\(UUID().uuidString).json")
        defer { try? FileManager.default.removeItem(at: url) }
        let first = SimulatedHub(storageURL: url, calendar: utc, now: date(7, 12))
        try await first.send(.setVolume(77))
        let second = SimulatedHub(storageURL: url, calendar: utc, now: date(7, 13))
        #expect(await second.snapshot.speaker.volume == 77)
    }
}
