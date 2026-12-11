import Foundation
import Testing
@testable import BedussiKit

@Suite struct ModelTests {
    @Test func movementIsAveragedOverTheSamplesThatHaveIt() {
        let at = Date(timeIntervalSince1970: 1_796_800_000)
        let sample = { (offset: Double, movement: Double?) in
            VitalSample(time: at.addingTimeInterval(offset), heartRate: 60, breathingRate: 14, hrv: 40, bedTemperature: 30, movement: movement)
        }
        var night = NightSummary(id: "n", side: .left, bedIn: at, bedOut: at.addingTimeInterval(900), samples: [sample(0, nil), sample(300, nil)])
        #expect(night.averageMovement == nil)
        night.samples = [sample(0, 0.3), sample(300, nil), sample(600, 0.1)]
        #expect(abs((night.averageMovement ?? 0) - 0.2) < 1e-9)
    }

    @Test func aSampleSavedBeforeMovementStillDecodes() throws {
        let old = #"{"time":0,"heartRate":60,"breathingRate":14,"hrv":40,"bedTemperature":30}"#
        let sample = try JSONDecoder().decode(VitalSample.self, from: Data(old.utf8))
        #expect(sample.movement == nil && sample.heartRate == 60)
    }

    @Test func simulatedNightsHaveMovementAsAShare() {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC") ?? .gmt
        let nights = SimulatedNights.make(side: .left, endingOn: Date(timeIntervalSince1970: 1_796_800_000), count: 3, calendar: calendar)
        for night in nights {
            let shares = night.samples.compactMap(\.movement)
            #expect(shares.count == night.samples.count)
            #expect(shares.allSatisfy { (0...1).contains($0) })
            // Mostly still, with some movement.
            #expect(shares.filter { $0 == 0 }.count > shares.count / 2)
            #expect((night.averageMovement ?? 0) > 0)
        }
    }

    @Test func aNightPlanWithoutFollowSleepDecodesAsOff() throws {
        // What a hub sends for a profile with follow sleep off, and any hub from before it.
        let json = #"{"bedtime":{"minutes":1320},"bedtimeLevel":0,"nightLevel":-20,"dawnLevel":0,"leadMinutes":30,"nightAfterMinutes":60,"dawnAfterMinutes":240,"offAfterAlarmMinutes":30,"fallbackMinutes":600}"#
        var night = try JSONDecoder().decode(NightPlan.self, from: Data(json.utf8))
        #expect(night.followSleep == false)
        night.followSleep = true
        let sent = try JSONDecoder().decode(NightPlan.self, from: JSONEncoder().encode(night))
        #expect(sent == night)
    }

    @Test func scaleShowsTenLevelsPerPoint() {
        #expect(TemperatureUnit.scale.formatted(level: -50) == "−5")
        #expect(TemperatureUnit.scale.formatted(level: 40) == "+4")
        #expect(TemperatureUnit.scale.formatted(level: 0) == "0")
    }

    @Test func steppingStopsAtTheLimit() {
        let limits = TemperatureLimits()
        #expect(TemperatureUnit.scale.stepped(level: -50, by: -1, limits: limits) == -60)
        #expect(TemperatureUnit.scale.stepped(level: 100, by: 1, limits: limits) == 100)
    }

    @Test func levelsMapToDegrees() {
        #expect(Temperature.fahrenheit(level: 0) == 82.5)
        #expect(Temperature.level(fahrenheit: 110) == 100)
    }

    @Test func timeOfDayWrapsPastMidnight() {
        #expect(TimeOfDay(hour: 6).minutes(after: TimeOfDay(hour: 22)) == 480)
        #expect(TimeOfDay(minutes: -30) == TimeOfDay(hour: 23, minute: 30))
    }

    @Test func alarmFiresOnItsNextChosenDay() {
        let alarm = Alarm(time: TimeOfDay(hour: 6, minute: 30), weekdays: [.monday])
        // 2026-12-07 is a Monday.
        #expect(alarm.nextFireDate(after: date(7, 7), calendar: utc) == date(14, 6, 30))
    }

    @Test func nightMovesThroughItsPhases() {
        let profile = Profile(
            name: "A",
            zone: .left,
            night: NightPlan(bedtime: TimeOfDay(hour: 22), bedtimeLevel: 0, nightLevel: -50, dawnLevel: 10),
            alarms: [Alarm(time: TimeOfDay(hour: 6, minute: 30))]
        )
        #expect(profile.target(at: date(7, 21), calendar: utc) == nil)
        #expect(profile.target(at: date(7, 21, 45), calendar: utc)?.phase == .bedtime)
        #expect(profile.target(at: date(7, 23, 30), calendar: utc)?.level == -50)
        #expect(profile.target(at: date(8, 3, 30), calendar: utc)?.phase == .dawn)
        // Off half an hour after the alarm.
        #expect(profile.target(at: date(8, 6, 59), calendar: utc) != nil)
        #expect(profile.target(at: date(8, 7), calendar: utc) == nil)
    }

    @Test func nightWithoutAnAlarmRunsTenHours() {
        let profile = Profile(name: "A", zone: .left, night: NightPlan(bedtime: TimeOfDay(hour: 22)))
        #expect(profile.target(at: date(8, 7, 59), calendar: utc) != nil)
        #expect(profile.target(at: date(8, 8), calendar: utc) == nil)
    }
}
