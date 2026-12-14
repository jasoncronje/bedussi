import Foundation
import Testing
@testable import BedussiKit

@MainActor
private final class PendingAlerts: PhoneAlarmCenter {
    var ids: Set<String> = ["unrelated"]
    var reads = 0
    var onAdd: (() throws -> Void)?

    func pendingIDs() async -> [String] {
        reads += 1
        return Array(ids)
    }

    func remove(_ ids: [String]) {
        self.ids.subtract(ids)
    }

    func add(_ alarm: PhoneAlarm, id: String) async throws {
        try onAdd?()
        ids.insert(id)
    }
}

@MainActor
@Suite struct PhoneAlarmTests {
    private let now = Date(timeIntervalSince1970: 1_800_000_000)
    private let profile = Profile(name: "Alex", zone: .left, alarms: [Alarm(weekdays: [.tuesday, .friday])])

    private func snapshot() -> HubSnapshot {
        var bed = HubSnapshot(hubName: "Bed", hubVersion: "", profiles: [profile])
        bed.isControlling = true
        return bed
    }

    private func apply(_ json: String, to bed: inout HubSnapshot) throws {
        try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &bed)
    }

    @Test func phoneAlarmsFollowTheBedAcrossZoneChanges() throws {
        var bed = snapshot()
        let start = try Date("2026-12-14T00:30:00Z", strategy: .iso8601)
        let time = TimeOfDay(hour: 21)
        let once = Alarm(time: time)
        let repeatAlarm = Alarm(time: time, weekdays: [.sunday])
        bed.profiles[0].alarms = [once, repeatAlarm]
        for (id, expected) in [("America/New_York", "2026-12-14T02:00:00Z"),
                               ("Asia/Tokyo", "2026-12-14T12:00:00Z")] {
            try apply(#"{"timeZone":"\#(id)"}"#, to: &bed)
            let plan = bed.phoneAlarms(for: profile.id, now: start)
            let date = try Date(expected, strategy: .iso8601)
            #expect(plan[PhoneAlarm.prefix + "\(once.id).once"]?.trigger == .once(date))
            #expect(plan[PhoneAlarm.prefix + "\(repeatAlarm.id).1"]?.trigger == .weekly(.sunday, time, timeZone: TimeZone(identifier: id)))
        }
        try apply(#"{"timeZone":"unknown"}"#, to: &bed)
        #expect(bed.alarmCalendar == Calendar.current)
    }

    @Test func phoneAlarmsUseTheFirstFoldAndPreserveMinutesAcrossTheGap() throws {
        var bed = snapshot()
        try apply(#"{"timeZone":"America/New_York"}"#, to: &bed)
        for (start, hour, expected) in [("2026-03-08T06:55:00Z", 2, "2026-03-08T07:30:00Z"),
                                        ("2026-11-01T04:55:00Z", 1, "2026-11-01T05:30:00Z")] {
            let time = TimeOfDay(hour: hour, minute: 30)
            let once = Alarm(time: time)
            let weekly = Alarm(time: time, weekdays: [.sunday])
            bed.profiles[0].alarms = [once, weekly]
            let now = try Date(start, strategy: .iso8601)
            let date = try Date(expected, strategy: .iso8601)
            let plan = bed.phoneAlarms(for: profile.id, now: now)
            #expect(plan[PhoneAlarm.prefix + "\(once.id).once"]?.trigger == .once(date))
            #expect(weekly.nextFireDate(after: now, calendar: bed.alarmCalendar) == date)
            if hour == 2 {
                let key = PhoneAlarm.prefix + "\(weekly.id).1"
                #expect(plan[key]?.trigger == .once(date))
                let restored = bed.phoneAlarms(for: profile.id, now: date)
                #expect(restored[key]?.trigger == .weekly(.sunday, time, timeZone: bed.alarmCalendar.timeZone))
            }
        }
    }

    @Test func gapAddsOnlyTheMissingWakeAndKeepsWeeklyDelivery() throws {
        var bed = snapshot()
        try apply(#"{"timeZone":"America/New_York"}"#, to: &bed)
        let time = TimeOfDay(hour: 2, minute: 30)
        let alarm = Alarm(time: time, weekdays: [.sunday])
        bed.profiles[0].alarms = [alarm]
        let start = try Date("2026-03-08T06:55:00Z", strategy: .iso8601)
        let shifted = try Date("2026-03-08T07:30:00Z", strategy: .iso8601)
        let next = try Date("2026-03-15T06:30:00Z", strategy: .iso8601)
        let key = PhoneAlarm.prefix + "\(alarm.id).1"
        let weekly = PhoneAlarm.Trigger.weekly(.sunday, time, timeZone: bed.alarmCalendar.timeZone)
        let missed = bed.phoneAlarms(for: profile.id, now: start) { _ in next }
        #expect(missed.count == 2)
        #expect(missed[key]?.trigger == weekly)
        #expect(missed[key + ".gap"]?.trigger == .once(shifted))
        let normalized = bed.phoneAlarms(for: profile.id, now: start) { _ in shifted }
        #expect(normalized.count == 1)
        #expect(normalized[key]?.trigger == weekly)
        let wrong = bed.phoneAlarms(for: profile.id, now: start) { _ in shifted.addingTimeInterval(-1800) }
        #expect(wrong.count == 64)
        #expect(wrong[key]?.trigger == .once(shifted))
        #expect(wrong.values.contains { $0.trigger == .once(next) })
    }

    @Test func skippedWeekKeepsLaterWeeksAcrossDSTAndReleasesSlotsOnRestore() async throws {
        var bed = snapshot()
        let alarm = Alarm(time: TimeOfDay(hour: 2, minute: 30), weekdays: [.sunday])
        bed.profiles[0].alarms = [alarm]
        let start = try Date("2026-02-28T12:00:00Z", strategy: .iso8601)
        let skip = try Date("2026-03-01T07:30:00Z", strategy: .iso8601)
        let shifted = try Date("2026-03-08T07:30:00Z", strategy: .iso8601)
        let next = try Date("2026-03-15T06:30:00Z", strategy: .iso8601)
        try apply("""
        {"timeZone":"America/New_York","skippedAlarms":[
          {"profileId":"\(profile.id)","alarmId":"\(alarm.id)","weekday":1,
           "fireMs":\(skip.timeIntervalSince1970 * 1000),"nextWeekMs":\(shifted.timeIntervalSince1970 * 1000)}
        ]}
        """, to: &bed)
        let plan = bed.phoneAlarms(for: profile.id, now: start)
        let dates = Set(plan.values.map(\.nextFire))
        #expect(dates.count == 64)
        #expect(dates.min() == shifted)
        #expect(dates.contains(next))
        let center = PendingAlerts()
        let sync = PhoneAlarmSync()
        sync.update(plan, center: center)
        await sync.worker?.value
        #expect(center.ids.count == 64)
        #expect(center.ids.contains("unrelated"))
        let last = try #require(PhoneAlarm.ordered(plan).last?.key)
        #expect(!center.ids.contains(last))
        sync.update(bed.phoneAlarms(for: profile.id, now: shifted), center: center)
        await sync.worker?.value
        #expect(center.ids == ["unrelated", PhoneAlarm.prefix + "\(alarm.id).1"])
    }

    @Test func dailyAlarmsFitAlongsideSnoozes() throws {
        var bed = snapshot()
        bed.profiles[0].alarms = (0..<16).map { Alarm(time: TimeOfDay(hour: 7, minute: $0), weekdays: Set(Weekday.allCases)) }
        let nap = UUID()
        try apply("""
        {"alarms":[{"id":"\(nap)","isNap":true,"profileId":"\(profile.id)","snoozedUntilMs":1800000540000}]}
        """, to: &bed)
        let plan = bed.phoneAlarms(for: profile.id, now: now)
        #expect(plan.count == 17)
        #expect(plan.keys.filter { $0.hasSuffix(".daily") }.count == 16)
        #expect(plan[PhoneAlarm.prefix + "\(nap).snooze"]?.trigger == .once(now.addingTimeInterval(540)))
    }

    @Test func dailyAlarmCoversTheGapEvenWhenAnotherWakeComesFirst() throws {
        var bed = snapshot()
        try apply(#"{"timeZone":"America/New_York"}"#, to: &bed)
        let alarm = Alarm(time: TimeOfDay(hour: 2, minute: 30), weekdays: Set(Weekday.allCases))
        bed.profiles[0].alarms = [alarm]
        let start = try Date("2026-03-06T06:00:00Z", strategy: .iso8601)
        let shifted = try Date("2026-03-08T07:30:00Z", strategy: .iso8601)
        let following = try Date("2026-03-15T06:30:00Z", strategy: .iso8601)
        let plan = bed.phoneAlarms(for: profile.id, now: start) { _ in following }
        #expect(plan.count == 8)
        #expect(plan[PhoneAlarm.prefix + "\(alarm.id).1.gap"]?.trigger == .once(shifted))
        #expect(bed.phoneAlarms(for: profile.id, now: shifted).count == 1)
    }

    @Test func coldLaunchRemovesOnlyObsoleteBedussiRequests() async {
        var bed = snapshot()
        bed.profiles[0].alarms[0].isEnabled = false
        let center = PendingAlerts()
        center.ids.insert(PhoneAlarm.prefix + "stale")
        let sync = PhoneAlarmSync()
        let plan = bed.phoneAlarms(for: profile.id, now: now)
        sync.update(plan, center: center)
        await sync.worker?.value
        #expect(center.ids == ["unrelated"])
        sync.update(plan, center: center)
        #expect(center.reads == 1)
        #expect(sync.worker == nil)
    }

    @Test func removingTheLastProfileClearsPendingRequestsAcrossRelaunch() async throws {
        var bed = snapshot()
        let center = PendingAlerts()
        let sync = PhoneAlarmSync()
        sync.update(bed.phoneAlarms(for: profile.id, now: now), center: center)
        await sync.worker?.value
        #expect(center.ids.count == 3)
        try apply("{}", to: &bed)
        try apply(#"{"profiles":[{"id":"unreadable"}]}"#, to: &bed)
        #expect(bed.profiles == [profile])
        try apply(#"{"profiles":[]}"#, to: &bed)
        #expect(bed.profiles.isEmpty)
        for launch in [sync, PhoneAlarmSync()] {
            launch.update(bed.phoneAlarms(for: profile.id, now: now), center: center)
            await launch.worker?.value
            #expect(center.ids == ["unrelated"])
        }
    }

    @Test func shadowModeClearsRepeatsAndSnoozesUntilControlReturns() async throws {
        var bed = snapshot()
        let nap = UUID()
        let center = PendingAlerts()
        let sync = PhoneAlarmSync()
        for mode in ["control", "shadow", "control"] {
            try apply("""
            {"hub":{"mode":"\(mode)"},"alarms":[
                {"id":"\(nap)","isNap":true,"profileId":"\(profile.id)","snoozedUntilMs":1800000540000},
                {"id":"missing","startedAtMs":1800000000000}
            ]}
            """, to: &bed)
            #expect((bed.ringingAlarm(for: profile.id) == nil) == (mode == "shadow"))
            let plan = bed.phoneAlarms(for: profile.id, now: now)
            sync.update(plan, center: center)
            await sync.worker?.value
            #expect(center.ids.count == (mode == "control" ? 4 : 1))
        }
        #expect(bed.phoneAlarms(for: nil, now: now).isEmpty)
    }

    @Test func deletingTheLastProfileKeepsStopForTheLiveAlarm() throws {
        var bed = snapshot()
        let alarm = profile.alarms[0].id
        let ring = #"{"id":"\#(alarm)","sides":["left"],"startedAtMs":1800000000000}"#
        try apply(#"{"alarms":[\#(ring)]}"#, to: &bed)
        #expect(bed.ringingAlarm(for: profile.id)?.snoozeID == alarm)
        try apply(#"{"profiles":[],"alarms":[\#(ring)]}"#, to: &bed)
        let orphan = try #require(bed.ringingAlarm(for: nil))
        #expect(orphan.snoozeID == nil)
        #expect(WireCommand(orphan.stopCommand)?.alarmId == alarm.uuidString)
        #expect(bed.phoneAlarms(for: nil, now: now).isEmpty)
    }

    @Test func offSkipsOneWakeAndKeepsOtherDaysAndNewAlarms() throws {
        var bed = snapshot()
        let weekly = profile.alarms[0]
        let once = Alarm(time: weekly.time)
        let added = Alarm(time: weekly.time)
        bed.profiles[0].alarms += [once, added]
        let original = bed.phoneAlarms(for: profile.id, now: now)
        #expect(original.count == 4)
        let next = Date(timeIntervalSince1970: 1_800_608_400)
        try apply("""
        {"skippedAlarms":[
          {"profileId":"\(profile.id)","alarmId":"\(weekly.id)","fireMs":1800003600000,"weekday":3,"nextWeekMs":1800608400000},
          {"profileId":"\(profile.id)","alarmId":"\(once.id)","fireMs":1800003600000,"weekday":3,"nextWeekMs":null}
        ]}
        """, to: &bed)
        let plan = bed.phoneAlarms(for: profile.id, now: now)
        #expect(plan.count == 64)
        #expect(plan[PhoneAlarm.prefix + "\(weekly.id).3"]?.trigger == .once(next))
        #expect(plan[PhoneAlarm.prefix + "\(weekly.id).6"]?.trigger == .weekly(.friday, weekly.time))
        #expect(plan.values.contains { $0.alarmID == added.id })
        #expect(!plan.values.contains { $0.alarmID == once.id })
        try apply(#"{"skippedAlarms":[]}"#, to: &bed)
        #expect(bed.phoneAlarms(for: profile.id, now: now) == original)
    }

    @Test func anOlderAddCannotRestoreAlertsAfterCleanup() async {
        let sync = PhoneAlarmSync()
        let center = PendingAlerts()
        center.onAdd = { sync.update([:], center: center) }
        sync.update(snapshot().phoneAlarms(for: profile.id, now: now), center: center)
        await sync.worker?.value
        center.onAdd = nil
        #expect(center.ids == ["unrelated"])
        #expect(center.reads == 2)
    }

    @Test func failedRequestsRetryOnTheNextSnapshot() async {
        let sync = PhoneAlarmSync()
        let center = PendingAlerts()
        let wanted = snapshot().phoneAlarms(for: profile.id, now: now)
        center.onAdd = { throw CancellationError() }
        sync.update(wanted, center: center)
        await sync.worker?.value
        #expect(center.ids == ["unrelated"])
        center.onAdd = nil
        sync.update(wanted, center: center)
        await sync.worker?.value
        #expect(center.ids.count == 3)
    }
}
