import Foundation

public enum PhoneAlarmAction: String, Sendable {
    case stop, snooze

    /// UIKit can update the scene snapshot synchronously inside completion.
    /// Finish on the main actor even for a plain tap or an invalid payload.
    public static func receive(
        identifier: String, alarmID: String?,
        enqueue: @escaping @MainActor (Self, UUID) -> Void,
        completion: @escaping @Sendable () -> Void
    ) {
        Task { @MainActor in
            defer { completion() }
            guard let action = Self(rawValue: identifier),
                  let id = alarmID.flatMap(UUID.init(uuidString:)) else { return }
            enqueue(action, id)
        }
    }
}
