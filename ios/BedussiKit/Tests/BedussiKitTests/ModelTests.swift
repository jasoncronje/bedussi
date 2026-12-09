import Foundation
import Testing
@testable import BedussiKit

@Suite struct TemperatureTests {
    @Test func levelsMapToFreeSleepRange() {
        #expect(Temperature.fahrenheit(level: -100) == 55)
        #expect(Temperature.fahrenheit(level: 0) == 82.5)
        #expect(Temperature.fahrenheit(level: 100) == 110)
    }

    @Test(arguments: TemperatureUnit.allCases)
    func everySteppedDegreeRoundTrips(unit: TemperatureUnit) {
        let limits = TemperatureLimits()
        var level = unit.snapped(level: -100, limits: limits)
        var seen = 0
        while true {
            #expect(unit.level(degrees: unit.degrees(level: level)) == level)
            let next = unit.stepped(level: level, by: 1, limits: limits)
            if next == level { break }
            #expect(unit.degrees(level: next) == unit.degrees(level: level) + unit.step)
            level = next
            seen += 1
        }
        #expect(seen > 50)
    }

    @Test func steppingStopsAtHardLimits() {
        let limits = TemperatureLimits(minLevel: -20, maxLevel: 20)
        #expect(TemperatureUnit.fahrenheit.stepped(level: 20, by: 1, limits: limits) == 20)
        #expect(TemperatureUnit.fahrenheit.snapped(level: 90, limits: limits) == 20)
    }
}

@Suite struct ScheduleTests {
    let night = DaySchedule(
        isEnabled: true,
        bedtime: TimeOfDay(hour: 22),
        bedtimeLevel: -10,
        wake: TimeOfDay(hour: 7),
        phases: [
            SchedulePhase(start: TimeOfDay(hour: 5, minute: 30), level: 10),
            SchedulePhase(start: TimeOfDay(hour: 23, minute: 30), level: -35),
            SchedulePhase(start: TimeOfDay(hour: 12), level: 99),
        ]
    )

    @Test func phasesAreOrderedAcrossMidnightAndClippedToTheNight() {
        #expect(night.durationMinutes == 540)
        #expect(night.orderedPhases.map(\.level) == [-35, 10])
    }

    @Test func nightBelongsToTheDayItStarts() {
        var week = WeeklySchedule()
        week[.monday] = night

        #expect(week.level(at: date(7, 21, 59), calendar: utc) == nil)
        #expect(week.level(at: date(7, 22), calendar: utc) == -10)
        #expect(week.level(at: date(7, 23, 30), calendar: utc) == -35)
        #expect(week.level(at: date(8, 2), calendar: utc) == -35)
        #expect(week.level(at: date(8, 6), calendar: utc) == 10)
        #expect(week.level(at: date(8, 7), calendar: utc) == nil)
        // Tuesday has no schedule of its own.
        #expect(week.level(at: date(8, 23), calendar: utc) == nil)
    }

    @Test func disabledNightDoesNothing() {
        var off = night
        off.isEnabled = false
        var week = WeeklySchedule()
        week[.monday] = off
        #expect(week.level(at: date(7, 23), calendar: utc) == nil)
    }
}

@Suite struct AlarmTests {
    @Test func nextFireSkipsToAnAllowedWeekday() {
        let alarm = Alarm(time: TimeOfDay(hour: 6, minute: 30), weekdays: [.monday, .friday])
        #expect(alarm.nextFireDate(after: date(7, 6), calendar: utc) == date(7, 6, 30))
        #expect(alarm.nextFireDate(after: date(7, 6, 30), calendar: utc) == date(11, 6, 30))
        #expect(alarm.nextFireDate(after: date(11, 7), calendar: utc) == date(14, 6, 30))
    }

    @Test func onceAlarmFiresAtTheNextTime() {
        let alarm = Alarm(time: TimeOfDay(hour: 6, minute: 30))
        #expect(alarm.nextFireDate(after: date(7, 7), calendar: utc) == date(8, 6, 30))
    }

    @Test func disabledAlarmNeverFires() {
        let alarm = Alarm(weekdays: [], isEnabled: false)
        #expect(alarm.nextFireDate(after: date(7, 0), calendar: utc) == nil)
    }
}
