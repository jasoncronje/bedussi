import Foundation

/// The hub lists a skipped wake only if none of the profile's sides will ring.
struct SkippedAlarm: Codable, Equatable, Sendable {
    let profileId: UUID
    let alarmId: UUID
    let fireMs: Double
    let weekday: Weekday
    let nextWeekMs: Double?
}

/// One pending notification. Weekly repeats and their one-week replacements
/// share an identifier so switching between them cannot leave two alerts.
public struct PhoneAlarm: Equatable, Sendable {
    public enum Trigger: Equatable, Sendable {
        case once(Date)
        case weekly(Weekday, TimeOfDay)
    }

    public static let prefix = "bedussi.alarm."
    public let alarmID: UUID
    public let name: String
    public let time: TimeOfDay?
    public let trigger: Trigger
}

extension HubSnapshot {
    public func phoneAlarms(for profileID: UUID?, now: Date = .now) -> [String: PhoneAlarm] {
        guard isControlling == true, let profile = profile(profileID) else { return [:] }
        let name = sentenceName(profile)
        var plan: [String: PhoneAlarm] = [:]
        func add(_ id: UUID, _ key: String, _ time: TimeOfDay?, _ trigger: PhoneAlarm.Trigger) {
            plan[PhoneAlarm.prefix + "\(id).\(key)"] = PhoneAlarm(alarmID: id, name: name, time: time, trigger: trigger)
        }

        if profile.isRunning {
            for alarm in profile.alarms where alarm.isEnabled {
                let skip = skippedAlarms?.first { $0.profileId == profile.id && $0.alarmId == alarm.id }
                if alarm.weekdays.isEmpty {
                    if skip == nil, let date = alarm.nextFireDate(after: now) {
                        add(alarm.id, "once", alarm.time, .once(date))
                    }
                    continue
                }
                for day in alarm.weekdays {
                    let key = String(day.rawValue)
                    if let skip, skip.weekday == day, skip.fireMs > now.timeIntervalSince1970 * 1000 {
                        if let next = skip.nextWeekMs {
                            add(alarm.id, key, alarm.time, .once(Date(timeIntervalSince1970: next / 1000)))
                        }
                    } else {
                        add(alarm.id, key, alarm.time, .weekly(day, alarm.time))
                    }
                }
            }
        }
        for active in activeAlarms where active.profileID == profile.id {
            guard let until = active.snoozedUntil, until > now else { continue }
            let time = profile.alarms.first { $0.id == active.id }?.time
            guard active.isNap || time != nil else { continue }
            add(active.id, "snooze", time, .once(until))
        }
        return plan
    }
}
