import Foundation
import Testing
@testable import BedussiKit

@Suite struct ModelTests {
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
