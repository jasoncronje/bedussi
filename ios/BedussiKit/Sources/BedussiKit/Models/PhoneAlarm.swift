import Foundation

/// The hub lists a skipped wake only if none of the profile's sides will ring.
struct SkippedAlarm: Codable, Equatable, Sendable {
    let profileId: UUID
    let alarmId: UUID
    let fireMs: Double
    let weekday: Weekday
    let nextWeekMs: Double?
}

/// The primary request keeps its identifier when it switches trigger types.
public struct PhoneAlarm: Equatable, Sendable {
    public enum Trigger: Equatable, Sendable {
        case once(Date)
        case daily(TimeOfDay, timeZone: TimeZone?)
        case weekly(Weekday, TimeOfDay, timeZone: TimeZone? = nil)
    }

    public static let prefix = "bedussi.alarm."
    public let alarmID: UUID
    public let name: String
    public let time: TimeOfDay?
    public let trigger: Trigger
    let nextFire: Date

    // Apple's documented legacy per-app ceiling. Reserve space for other
    // features at reconciliation, and always install imminent alerts first.
    static let limit = 64

    static func ordered(_ plan: [String: PhoneAlarm]) -> [(key: String, value: PhoneAlarm)] {
        plan.sorted {
            if $0.value.nextFire != $1.value.nextFire { return $0.value.nextFire < $1.value.nextFire }
            return $0.key < $1.key
        }
    }
}

extension HubSnapshot {
    public var alarmCalendar: Calendar {
        guard let zone = timeZone.flatMap(TimeZone.init(identifier:)) else { return .current }
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = zone
        return calendar
    }

    public func phoneAlarms(
        for profileID: UUID?, now: Date = .now,
        nextWeeklyMatch: (DateComponents) -> Date? = { _ in nil }
    ) -> [String: PhoneAlarm] {
        guard isControlling == true, let profile = profile(profileID) else { return [:] }
        let calendar = alarmCalendar
        let zone = timeZone.flatMap(TimeZone.init(identifier:))
        let name = sentenceName(profile)
        var plan: [String: PhoneAlarm] = [:]
        var deferred: [(alarm: Alarm, day: Weekday, date: Date)] = []
        func add(_ id: UUID, _ key: String, _ time: TimeOfDay?, _ date: Date, _ trigger: PhoneAlarm.Trigger) {
            plan[PhoneAlarm.prefix + "\(id).\(key)"] = PhoneAlarm(
                alarmID: id, name: name, time: time, trigger: trigger, nextFire: date
            )
        }

        if profile.isRunning {
            for alarm in profile.alarms where alarm.isEnabled {
                let skips = skippedAlarms?.filter { $0.profileId == profile.id && $0.alarmId == alarm.id } ?? []
                guard let first = alarm.nextFireDate(after: now, calendar: calendar) else { continue }
                if alarm.weekdays.isEmpty {
                    if skips.isEmpty { add(alarm.id, "once", alarm.time, first, .once(first)) }
                    continue
                }
                let pending = skips.filter { $0.fireMs > now.timeIntervalSince1970 * 1000 }
                if alarm.weekdays.count == 7, pending.isEmpty,
                   !alarm.time.hasGapThisWeek(after: now, calendar: calendar) {
                    add(alarm.id, "daily", alarm.time, first, .daily(alarm.time, timeZone: zone))
                    continue
                }
                for day in alarm.weekdays {
                    let key = String(day.rawValue)
                    var weekly = alarm
                    weekly.weekdays = [day]
                    if let skip = pending.first(where: { $0.weekday == day }) {
                        guard let ms = skip.nextWeekMs, ms > skip.fireMs else { continue }
                        let date = Date(timeIntervalSince1970: ms / 1000)
                        add(alarm.id, key, alarm.time, date, .once(date))
                        deferred.append((weekly, day, date))
                        continue
                    }
                    guard let next = weekly.nextFireDate(after: now, calendar: calendar) else { continue }
                    let trigger = PhoneAlarm.Trigger.weekly(day, alarm.time, timeZone: zone)
                    if TimeOfDay(date: next, calendar: calendar) == alarm.time {
                        add(alarm.id, key, alarm.time, next, trigger)
                        continue
                    }

                    // Probe the actual OS trigger. It can normalize the gap,
                    // skip this week, or choose a different time on this day.
                    let parts = DateComponents(timeZone: zone, hour: alarm.time.hour, minute: alarm.time.minute, weekday: day.rawValue)
                    let match = nextWeeklyMatch(parts)
                    if match == next {
                        add(alarm.id, key, alarm.time, next, trigger)
                    } else if let match, match > next, !calendar.isDate(match, inSameDayAs: next) {
                        add(alarm.id, key, alarm.time, match, trigger)
                        add(alarm.id, key + ".gap", alarm.time, next, .once(next))
                    } else {
                        add(alarm.id, key, alarm.time, next, .once(next))
                        deferred.append((weekly, day, next))
                    }
                }
            }
        }
        for active in activeAlarms where active.profileID == profile.id {
            guard let until = active.snoozedUntil, until > now else { continue }
            let time = profile.alarms.first { $0.id == active.id }?.time
            guard active.isNap || time != nil else { continue }
            add(active.id, "snooze", time, until, .once(until))
        }
        // UNCalendarNotificationTrigger has no delayed start. Fill spare
        // slots in date order until the next sync can restore weekly rules.
        while !deferred.isEmpty && plan.count < PhoneAlarm.limit {
            var following: [(alarm: Alarm, day: Weekday, date: Date)] = []
            for (alarm, day, date) in deferred {
                guard let week = calendar.date(byAdding: .day, value: 7, to: date) else { continue }
                let next = alarm.time.date(on: week, calendar: calendar)
                let key = "\(day.rawValue).after.\(Int(next.timeIntervalSince1970))"
                add(alarm.id, key, alarm.time, next, .once(next))
                following.append((alarm, day, next))
            }
            deferred = following
        }
        if plan.count <= PhoneAlarm.limit { return plan }
        return Dictionary(uniqueKeysWithValues: PhoneAlarm.ordered(plan).prefix(PhoneAlarm.limit).map { ($0.key, $0.value) })
    }
}

private extension TimeOfDay {
    func hasGapThisWeek(after now: Date, calendar: Calendar) -> Bool {
        // The transition can already have passed while the shifted wake is still ahead.
        let start = calendar.startOfDay(for: now)
        guard let transition = calendar.timeZone.nextDaylightSavingTimeTransition(after: start),
              transition.timeIntervalSince(now) < 8 * 86400 else { return false }
        let shifted = date(on: transition, calendar: calendar)
        return shifted > now && TimeOfDay(date: shifted, calendar: calendar) != self
    }
}
