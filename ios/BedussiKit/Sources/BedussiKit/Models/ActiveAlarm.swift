import Foundation

/// An alarm that is ringing or snoozed right now.
public struct ActiveAlarm: Codable, Equatable, Sendable, Identifiable {
    /// The id of the `Alarm` that fired. A nap's alarm has an id of its own.
    public var id: UUID
    public var profileID: UUID
    public var startedAt: Date
    public var snoozedUntil: Date?
    /// The hub stops it here by itself (3 minutes after it started). Nil when unknown.
    public var ringsUntil: Date?
    public var isNap: Bool

    public init(id: UUID, profileID: UUID, startedAt: Date, snoozedUntil: Date? = nil, ringsUntil: Date? = nil, isNap: Bool = false) {
        self.id = id
        self.profileID = profileID
        self.startedAt = startedAt
        self.snoozedUntil = snoozedUntil
        self.ringsUntil = ringsUntil
        self.isNap = isNap
    }

    public var isRinging: Bool { snoozedUntil == nil }
}
