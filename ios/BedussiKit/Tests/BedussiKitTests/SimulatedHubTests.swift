import Foundation
import Testing
@testable import BedussiKit

@Suite struct SimulatedHubTests {
    let start = date(7, 12)

    func makeHub(storageURL: URL? = nil) -> SimulatedHub {
        SimulatedHub(storageURL: storageURL, calendar: utc, now: start)
    }

    @Test func oneSleeperDrivesBothSides() async throws {
        let hub = makeHub()
        try await hub.apply(.setMode(.oneSleeper), now: start)
        try await hub.apply(.setPower(.both, isOn: true), now: start)
        try await hub.apply(.setLevel(.both, level: 40), now: start)

        let snapshot = await hub.snapshot
        #expect(snapshot.left == SideState(isOn: true, targetLevel: 40))
        #expect(snapshot.right == snapshot.left)
    }

    @Test func oneSideLeavesTheOtherAlone() async throws {
        let hub = makeHub()
        try await hub.apply(.setPower(.left, isOn: true), now: start)
        try await hub.apply(.setLevel(.left, level: -30), now: start)
        #expect(await hub.snapshot.right == SideState())
    }

    @Test func levelsAndAnglesAreClampedToHardLimits() async throws {
        let hub = makeHub()
        try await hub.apply(.setLevel(.left, level: 500), now: start)
        try await hub.apply(.moveBase(head: 500, feet: -5), now: start)
        try await hub.apply(.setVolume(900), now: start)

        let snapshot = await hub.snapshot
        #expect(snapshot.left.targetLevel == snapshot.limits.maxLevel)
        #expect(snapshot.base.targetHead == snapshot.baseLimits.maxHead)
        #expect(snapshot.base.targetFeet == 0)
        #expect(snapshot.speaker.volume == 100)
    }

    @Test func currentLevelAndBaseMoveTowardTheirTargets() async throws {
        let hub = makeHub()
        try await hub.apply(.setPower(.left, isOn: true), now: start)
        try await hub.apply(.setLevel(.left, level: 30), now: start)
        try await hub.apply(.moveBase(head: 20, feet: 0), now: start)

        await hub.tick(at: start.addingTimeInterval(2))
        var snapshot = await hub.snapshot
        #expect(snapshot.left.currentLevel == 4)
        #expect(snapshot.base.head == 8)
        #expect(snapshot.base.isMoving)

        await hub.tick(at: start.addingTimeInterval(60))
        snapshot = await hub.snapshot
        #expect(snapshot.left.currentLevel == 30)
        #expect(snapshot.base.head == 20)
        #expect(!snapshot.base.isMoving)
    }

    @Test func scheduleTurnsTheSideOnMovesItAndTurnsItOff() async throws {
        let hub = makeHub()
        await hub.tick(at: date(7, 22, 0, second: 1))
        #expect(await hub.snapshot.left == SideState(isOn: true, targetLevel: -10, currentLevel: -10))

        // A manual change holds until the schedule's next phase.
        try await hub.apply(.setLevel(.left, level: 5), now: date(7, 22, 10))
        await hub.tick(at: date(7, 23))
        #expect(await hub.snapshot.left.targetLevel == 5)

        await hub.tick(at: date(7, 23, 31))
        #expect(await hub.snapshot.left.targetLevel == -35)

        await hub.tick(at: date(8, 7, 1))
        #expect(await hub.snapshot.left.isOn == false)
    }

    @Test func alarmWarmsThenRingsSnoozesAndStops() async throws {
        let hub = makeHub()
        var snapshot = await hub.snapshot
        let alarm = try #require(snapshot.leftProfile.alarms.first)
        #expect(alarm.time == TimeOfDay(hour: 6, minute: 30))

        await hub.tick(at: date(8, 6, 9))
        #expect(await hub.snapshot.activeAlarms.isEmpty)

        // Thermal wake starts 20 minutes before.
        await hub.tick(at: date(8, 6, 11))
        snapshot = await hub.snapshot
        #expect(snapshot.left.targetLevel == alarm.thermalWakeLevel)
        #expect(snapshot.activeAlarms.isEmpty)

        await hub.tick(at: date(8, 6, 30, second: 1))
        snapshot = await hub.snapshot
        #expect(snapshot.activeAlarms.map(\.id) == [alarm.id])
        #expect(snapshot.activeAlarms.first?.isRinging == true)
        #expect(snapshot.speaker.playingID == "chimes")

        try await hub.apply(.snoozeAlarm(id: alarm.id), now: date(8, 6, 31))
        snapshot = await hub.snapshot
        #expect(snapshot.activeAlarms.first?.isRinging == false)
        #expect(snapshot.speaker.playingID == nil)

        await hub.tick(at: date(8, 6, 40, second: 1))
        #expect(await hub.snapshot.activeAlarms.first?.isRinging == true)

        try await hub.apply(.stopAlarm(id: alarm.id), now: date(8, 6, 41))
        snapshot = await hub.snapshot
        #expect(snapshot.activeAlarms.isEmpty)
        #expect(snapshot.speaker.playingID == nil)
        // A repeating alarm stays on for next time.
        #expect(snapshot.leftProfile.alarms.first?.isEnabled == true)
    }

    @Test func onceAlarmSwitchesItselfOffAfterRinging() async throws {
        let hub = makeHub()
        let alarm = Alarm(time: TimeOfDay(hour: 13), thermalWakeMinutes: 0)
        try await hub.apply(.saveAlarm(.right, alarm), now: start)

        await hub.tick(at: date(7, 13, 0, second: 1))
        let snapshot = await hub.snapshot
        #expect(snapshot.activeAlarms.map(\.id) == [alarm.id])
        #expect(snapshot.rightProfile.alarms.first { $0.id == alarm.id }?.isEnabled == false)
    }

    @Test func unansweredAlarmGivesUp() async throws {
        let hub = makeHub()
        let alarm = Alarm(time: TimeOfDay(hour: 13), thermalWakeMinutes: 0)
        try await hub.apply(.saveAlarm(.left, alarm), now: start)
        await hub.tick(at: date(7, 13, 0, second: 1))
        await hub.tick(at: date(7, 13, 11))
        #expect(await hub.snapshot.activeAlarms.isEmpty)
    }

    @Test func sleepTimerStopsTheSound() async throws {
        let hub = makeHub()
        try await hub.apply(.playSound(id: "rain", minutes: 30), now: start)
        await hub.tick(at: start.addingTimeInterval(29 * 60))
        #expect(await hub.snapshot.speaker.playingID == "rain")
        await hub.tick(at: start.addingTimeInterval(30 * 60))
        #expect(await hub.snapshot.speaker.playingID == nil)
    }

    @Test func badRequestsAreRefused() async {
        let hub = makeHub()
        await #expect(throws: HubError.self) {
            try await hub.apply(.playSound(id: "nope", minutes: nil), now: start)
        }
        await #expect(throws: HubError.self) {
            try await hub.apply(.stopAlarm(id: UUID()), now: start)
        }
        await #expect(throws: HubError.self) {
            try await hub.apply(.renameProfile(.left, name: "  "), now: start)
        }
    }

    @Test func stateSurvivesARestart() async throws {
        let url = FileManager.default.temporaryDirectory.appending(path: "bedussi-\(UUID().uuidString).json")
        defer { try? FileManager.default.removeItem(at: url) }

        let first = makeHub(storageURL: url)
        try await first.send(.setMode(.leftOnly))
        try await first.send(.setPower(.left, isOn: true))
        try await first.send(.setLevel(.left, level: 25))
        try await first.send(.moveBase(head: 30, feet: 10))
        try await first.send(.renameProfile(.left, name: "Alex"))
        let before = await first.snapshot

        let second = makeHub(storageURL: url)
        #expect(await second.snapshot == before)
    }

    @Test func snapshotsStreamStartsWithCurrentStateThenFollowsChanges() async throws {
        let hub = makeHub()
        var stream = await hub.snapshots().makeAsyncIterator()
        #expect(await stream.next()?.speaker.volume == 30)
        try await hub.send(.setVolume(55))
        #expect(await stream.next()?.speaker.volume == 55)
    }

    @Test func simulatedNightsAreRepeatableAndPlausible() async throws {
        let hub = makeHub()
        let nights = await hub.nights(for: .left)
        #expect(nights.count == 14)
        #expect(nights == SimulatedNights.make(side: .left, endingOn: .now, calendar: utc))
        for night in nights {
            #expect(night.timeInBed > .seconds(6 * 3600))
            #expect((40...90).contains(try #require(night.averageHeartRate)))
        }
    }
}
