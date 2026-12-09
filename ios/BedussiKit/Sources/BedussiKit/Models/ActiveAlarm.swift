import Foundation

/// An alarm that is ringing or snoozed right now.
public struct ActiveAlarm: Codable, Equatable, Sendable, Identifiable {
    /// The id of the `Alarm` that fired.
    public var id: UUID
    public var side: Side
    public var startedAt: Date
    public var snoozedUntil: Date?

    public init(id: UUID, side: Side, startedAt: Date, snoozedUntil: Date? = nil) {
        self.id = id
        self.side = side
        self.startedAt = startedAt
        self.snoozedUntil = snoozedUntil
    }

    public var isRinging: Bool { snoozedUntil == nil }
}
