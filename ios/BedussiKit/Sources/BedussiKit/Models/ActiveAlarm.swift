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

/// A ring this phone can control. The hub also accepts IDs outside the UUID format.
public struct RingingAlarm: Codable, Equatable, Sendable, Identifiable {
    public let id: String
    public let profileID: UUID?
    public let startedAt: Date
    public let ringsUntil: Date?
    public let isNap: Bool
    public let zone: Zone?

    public var snoozeID: UUID? { profileID == nil ? nil : UUID(uuidString: id) }

    public var stopCommand: HubCommand {
        if let snoozeID { return .stopAlarm(id: snoozeID) }
        return .stopHubAlarm(id: id)
    }
}

extension HubSnapshot {
    public func ringingAlarm(for profileID: UUID?) -> RingingAlarm? {
        if let profileID, let active = activeAlarms.first(where: { $0.isRinging && $0.profileID == profileID }) {
            return RingingAlarm(id: active.id.uuidString, profileID: profileID, startedAt: active.startedAt,
                                ringsUntil: active.ringsUntil, isNap: active.isNap, zone: active.zone)
        }
        return unmatchedRing
    }
}
