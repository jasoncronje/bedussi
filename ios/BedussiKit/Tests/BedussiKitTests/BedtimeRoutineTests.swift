import Foundation
import Testing
@testable import BedussiKit

struct BedtimeRoutineTests {
    private var calendar: Calendar {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(identifier: "America/Los_Angeles")!
        return c
    }

    /// 2026-12-11 is a Friday.
    private func at(_ day: Int, _ hour: Int, _ minute: Int = 0) -> Date {
        calendar.date(from: DateComponents(year: 2026, month: 12, day: day, hour: hour, minute: minute))!
    }

    private let weekend = BedtimeRoutine(
        name: "Weekend",
        weekdays: [.friday, .saturday],
        bedtime: TimeOfDay(hour: 0, minute: 30),
        bedtimeLevel: -40,
        basePresetID: BasePreset.builtIn[2].id,
        audio: .init(soundID: "rain", minutes: 45)
    )

    private var profile: Profile {
        Profile(name: "Alex", zone: .left, night: NightPlan(bedtime: TimeOfDay(hour: 22), bedtimeLevel: 0, nightLevel: -20), routines: [weekend])
    }

    @Test func aRoutineSetsItsEveningsBedtime() {
        #expect(profile.nextNight(after: at(11, 12), calendar: calendar)?.bedtime == at(12, 0, 30))
        #expect(profile.nextNight(after: at(11, 12), calendar: calendar)?.routine.name == "Weekend")
        #expect(profile.nextNight(after: at(10, 12), calendar: calendar)?.bedtime == at(12, 0, 30))
        #expect(profile.nextNight(after: at(13, 1), calendar: calendar)?.bedtime == at(19, 0, 30))
    }

    @Test func tonightDoesNotSkipAheadToTheNextSchedule() {
        #expect(profile.night(onEvening: at(10, 20), calendar: calendar) == nil)
        #expect(profile.night(onEvening: at(11, 20), calendar: calendar)?.bedtime == at(12, 0, 30))
    }

    @Test func noRoutineMeansNoNight() {
        var p = profile
        p.bedtimeRoutines[0].isEnabled = false
        #expect(p.nextNight(after: at(11, 12), calendar: calendar) == nil)
        p.bedtimeRoutines = []
        #expect(p.target(at: at(11, 22), calendar: calendar) == nil)
        p.routines = nil
        #expect(p.nextNight(after: at(11, 12), calendar: calendar) == nil)
    }

    @Test func itsLevelRunsBedtimeOnly() {
        #expect(profile.target(at: at(12, 0, 40), calendar: calendar)?.level == -40)
        #expect(profile.target(at: at(12, 2), calendar: calendar)?.level == -20)
        #expect(profile.target(at: at(10, 22, 10), calendar: calendar) == nil)
    }

    @Test func itDecidesElevationAndSound() {
        var p = profile
        p.base = BaseAutomation(movesAtBedtime: true, bedtimePresetID: BasePreset.builtIn[3].id)
        #expect(p.bedtimePresetID(for: weekend) == BasePreset.builtIn[2].id)
        #expect(p.bedtimePresetID(for: nil) == nil)
        var quiet = weekend
        quiet.basePresetID = nil
        quiet.audio = nil
        #expect(p.bedtimePresetID(for: quiet) == nil)
        #expect(p.bedtimeSound(for: quiet) == nil)
        #expect(p.bedtimeSound(for: weekend)?.soundID == "rain")
    }

    @Test func wireRoundTrip() throws {
        let data = try HubJSON.encoder.encode(profile)
        let json = try #require(JSONSerialization.jsonObject(with: data) as? [String: Any])
        let routine = try #require((json["routines"] as? [[String: Any]])?.first)
        #expect(routine["basePresetID"] as? String == BasePreset.builtIn[2].id.uuidString)
        #expect((routine["weekdays"] as? [Int])?.sorted() == [6, 7])
        let back = try HubJSON.decoder.decode(Profile.self, from: data)
        #expect(back.routines == profile.routines)
        #expect(back.night == profile.night)
        #expect(back.taps == profile.taps)
        #expect(back.base == profile.base)

        // A hub older than routines sends none; the app then sends none back.
        var old = profile
        old.routines = nil
        let oldJSON = try #require(JSONSerialization.jsonObject(with: HubJSON.encoder.encode(old)) as? [String: Any])
        #expect(oldJSON["routines"] == nil)
    }
}
