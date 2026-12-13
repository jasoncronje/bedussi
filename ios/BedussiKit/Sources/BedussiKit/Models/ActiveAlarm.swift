import Foundation

/// An alarm that is ringing or snoozed right now.
public struct ActiveAlarm: Codable, Equatable, Sendable, Identifiable {
    /// The id of the `Alarm` that fired. A nap's alarm has an id of its own.
    public var id: UUID
    public var profileID: UUID
    public var startedAt: Date
    public var snoozedUntil: Date?
    /// The hub stops it here by itself. Nil when unknown.
    public var ringsUntil: Date?
    public var isNap: Bool
    /// Manual Off can leave only one side of a shared alarm active.
    public var zone: Zone?

    public init(id: UUID, profileID: UUID, startedAt: Date, snoozedUntil: Date? = nil,
                ringsUntil: Date? = nil, isNap: Bool = false, zone: Zone? = nil) {
        self.id = id
        self.profileID = profileID
        self.startedAt = startedAt
        self.snoozedUntil = snoozedUntil
        self.ringsUntil = ringsUntil
        self.isNap = isNap
        self.zone = zone
    }

    public var isRinging: Bool { snoozedUntil == nil }
}
