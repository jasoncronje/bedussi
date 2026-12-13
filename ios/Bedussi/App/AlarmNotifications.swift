import BedussiKit
import Foundation
import Observation
import UserNotifications

/// How the phone learns an alarm rings while the app is in the background.
///
/// The hub has no way to wake a phone (no push), so the phone schedules its
/// own local notifications from the alarms it knows: one per weekday of each
/// enabled alarm of the profile whose alarms ring on this phone, one for a
/// one-time alarm, and one for a snooze's ring-again time. They fire at the
/// same minute the hub rings the bed, so they also stand in when the hub is
/// down. Stop and Snooze on a notification open the app, which sends them
/// to the hub. A notification whose alarm is no longer ringing is cleared
/// when the app next sees the hub's state.
@MainActor
@Observable
final class AlarmNotifications: NSObject, UNUserNotificationCenterDelegate {
    static let shared = AlarmNotifications()

    enum Action: String {
        case stop, snooze
    }

    /// Stop or Snooze tapped on a notification, waiting for a connected store.
    var pending: (action: Action, alarmID: UUID)?

    private static let category = "alarm"
    private static let prefix = "bedussi.alarm."
    @ObservationIgnored private var scheduled: [String: String] = [:]
    /// Nil until the first snapshot, so the first one always clears what
    /// rang while the app was not looking.
    @ObservationIgnored private var ringing: Set<UUID>?
    @ObservationIgnored private var askedPermission = false

    private var center: UNUserNotificationCenter { .current() }

    /// Called once at launch: actions, and this object as the delegate.
    func install() {
        let snooze = UNNotificationAction(identifier: Action.snooze.rawValue, title: "Snooze \(HubCommand.snoozeMinutes) min", options: [.foreground])
        let stop = UNNotificationAction(identifier: Action.stop.rawValue, title: "Stop", options: [.foreground])
        center.setNotificationCategories([
            UNNotificationCategory(identifier: Self.category, actions: [snooze, stop], intentIdentifiers: [], options: []),
        ])
        center.delegate = self
    }

    /// Brings the notifications in line with the hub's alarms. Cheap to call
    /// on every snapshot: it only touches the system when something changed.
    /// `profile` nil (no profile rings here, or the demo bed) removes them all.
    func update(_ snapshot: HubSnapshot, profile: Profile?, now: Date = .now) {
        let wanted = profile.map { requests(for: $0, snapshot: snapshot, now: now) } ?? [:]
        let signature = wanted.mapValues(\.signature)
        if signature != scheduled {
            scheduled = signature
            Task {
                let old = await center.pendingNotificationRequests().map(\.identifier).filter { $0.hasPrefix(Self.prefix) }
                center.removePendingNotificationRequests(withIdentifiers: old)
                for request in wanted.values.map(\.request) {
                    try? await center.add(request)
                }
            }
            if !wanted.isEmpty { askPermission() }
        }

        let nowRinging = Set(snapshot.activeAlarms.filter(\.isRinging).map(\.id))
        if nowRinging != ringing {
            ringing = nowRinging
            clearDelivered()
        }
    }

    /// Removes delivered notifications, and the app icon's badge, for alarms
    /// that no longer ring. Also called when the app comes to the front, since
    /// an alarm stopped while the app slept may leave the snapshot unchanged.
    func clearDelivered() {
        let nowRinging = ringing ?? []
        Task {
            let stale = await center.deliveredNotifications().filter { note in
                let id = note.request.content.userInfo["alarmID"] as? String
                return note.request.identifier.hasPrefix(Self.prefix) && !nowRinging.contains { $0.uuidString == id }
            }
            center.removeDeliveredNotifications(withIdentifiers: stale.map(\.request.identifier))
            if nowRinging.isEmpty { try? await center.setBadgeCount(0) }
        }
    }

    private func askPermission() {
        guard !askedPermission else { return }
        askedPermission = true
        Task { _ = try? await center.requestAuthorization(options: [.alert, .sound]) }
    }

    private struct Planned {
        var request: UNNotificationRequest
        var signature: String
    }

    private func requests(for profile: Profile, snapshot: HubSnapshot, now: Date) -> [String: Planned] {
        var out: [String: Planned] = [:]
        func add(_ key: String, id alarmID: UUID, time: TimeOfDay?, trigger: UNNotificationTrigger, signature: String) {
            let content = UNMutableNotificationContent()
            content.title = time.map { "Alarm · \($0.text)" } ?? "Nap over"
            content.body = "\(snapshot.sentenceName(profile))'s alarm is ringing on the bed."
            content.sound = .default
            content.interruptionLevel = .timeSensitive
            content.categoryIdentifier = Self.category
            content.userInfo = ["alarmID": alarmID.uuidString]
            let id = Self.prefix + key
            out[id] = Planned(request: UNNotificationRequest(identifier: id, content: content, trigger: trigger), signature: signature + content.body)
        }

        if profile.isRunning {
            for alarm in profile.alarms where alarm.isEnabled {
                let time = "\(alarm.time.hour):\(alarm.time.minute)"
                if alarm.weekdays.isEmpty {
                    guard let date = alarm.nextFireDate(after: now) else { continue }
                    let parts = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute], from: date)
                    add("\(alarm.id).once", id: alarm.id, time: alarm.time,
                        trigger: UNCalendarNotificationTrigger(dateMatching: parts, repeats: false), signature: "\(date)")
                } else {
                    for day in alarm.weekdays {
                        let parts = DateComponents(hour: alarm.time.hour, minute: alarm.time.minute, weekday: day.rawValue)
                        add("\(alarm.id).\(day.rawValue)", id: alarm.id, time: alarm.time,
                            trigger: UNCalendarNotificationTrigger(dateMatching: parts, repeats: true), signature: time)
                    }
                }
            }
        }
        for active in snapshot.activeAlarms where active.profileID == profile.id {
            guard let until = active.snoozedUntil, until > now else { continue }
            let time = profile.alarms.first { $0.id == active.id }?.time
            guard active.isNap || time != nil else { continue }
            let trigger = UNTimeIntervalNotificationTrigger(timeInterval: until.timeIntervalSince(now), repeats: false)
            add("\(active.id).snooze", id: active.id, time: time, trigger: trigger, signature: "\(until)")
        }
        return out
    }

    // MARK: UNUserNotificationCenterDelegate

    /// In the app the ringing screen shows instead.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        []
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        guard let action = Action(rawValue: response.actionIdentifier),
              let id = (response.notification.request.content.userInfo["alarmID"] as? String).flatMap(UUID.init(uuidString:)) else { return }
        await MainActor.run { pending = (action, id) }
    }
}
