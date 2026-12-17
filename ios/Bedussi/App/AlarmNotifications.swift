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
final class AlarmNotifications: NSObject, UNUserNotificationCenterDelegate, PhoneAlarmCenter {
    static let shared = AlarmNotifications()

    typealias Action = PhoneAlarmAction

    /// Stop or Snooze tapped on a notification, waiting for a connected store.
    var pending: (action: Action, alarmID: UUID)?

    private static let category = "alarm"
    private let sync = PhoneAlarmSync()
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
        let wanted = snapshot.phoneAlarms(for: profile?.id, now: now) { parts in
            UNCalendarNotificationTrigger(dateMatching: parts, repeats: true).nextTriggerDate()
        }
        sync.update(wanted, center: self)
        if !wanted.isEmpty { askPermission() }

        let nowRinging = Set(snapshot.activeAlarms.filter {
            snapshot.isControlling == true && profile != nil && $0.profileID == profile?.id && $0.isRinging
        }.map(\.id))
        if nowRinging != ringing {
            ringing = nowRinging
            clearDelivered()
        }
    }

    /// Removes delivered notifications, and the app icon's badge, for alarms
    /// that no longer ring. Also called when the app comes to the front, since
    /// an alarm stopped while the app slept may leave the snapshot unchanged.
    func clearDelivered() {
        Task {
            let delivered = await center.deliveredNotifications()
            let nowRinging = ringing ?? []
            let stale = delivered.filter { note in
                let id = note.request.content.userInfo["alarmID"] as? String
                return note.request.identifier.hasPrefix(PhoneAlarm.prefix) && !nowRinging.contains { $0.uuidString == id }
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

    func pendingIDs() async -> [String] {
        await center.pendingNotificationRequests().map(\.identifier)
    }

    func remove(_ ids: [String]) {
        center.removePendingNotificationRequests(withIdentifiers: ids)
    }

    func add(_ alarm: PhoneAlarm, id: String) async throws {
        let content = UNMutableNotificationContent()
        content.title = alarm.time.map { "Alarm · \($0.text)" } ?? "Nap over"
        content.body = "\(alarm.name)'s alarm."
        content.sound = .default
        content.interruptionLevel = .timeSensitive
        content.categoryIdentifier = Self.category
        content.userInfo = ["alarmID": alarm.alarmID.uuidString]

        let trigger: UNNotificationTrigger
        switch alarm.trigger {
        case .daily(let time, let zone):
            let parts = DateComponents(timeZone: zone, hour: time.hour, minute: time.minute)
            trigger = UNCalendarNotificationTrigger(dateMatching: parts, repeats: true)
        case .weekly(let day, let time, let zone):
            let parts = DateComponents(timeZone: zone, hour: time.hour, minute: time.minute, weekday: day.rawValue)
            trigger = UNCalendarNotificationTrigger(dateMatching: parts, repeats: true)
        case .once(let date):
            let interval = date.timeIntervalSinceNow
            guard interval > 0 else { return }
            trigger = UNTimeIntervalNotificationTrigger(timeInterval: interval, repeats: false)
        }
        try await center.add(UNNotificationRequest(identifier: id, content: content, trigger: trigger))
    }

    // MARK: UNUserNotificationCenterDelegate

    /// In the app the ringing screen shows instead.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        []
    }

    // The async delegate bridge can call UIKit back on a worker thread
    // even when the pending action itself was set on the main actor.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping @Sendable () -> Void
    ) {
        Action.receive(
            identifier: response.actionIdentifier,
            alarmID: response.notification.request.content.userInfo["alarmID"] as? String,
            enqueue: { self.pending = ($0, $1) },
            completion: completionHandler
        )
    }
}
