import Foundation

/// "In bed" or "Out of bed" on one side, tapped in the app: ground truth for
/// tuning presence detection (`docs/PRESENCE.md`, Validation). A label
/// changes nothing on the bed.
public struct PresenceLabel: Codable, Hashable, Identifiable, Sendable {
    public enum State: String, Codable, Sendable {
        case `in`
        case out
    }

    /// The hub's id for it, for undo.
    public var id: Int64
    public var side: Side
    public var state: State
    /// When it happened, on the hub's clock.
    public var at: Date
    /// The paired device that made it.
    public var device: String

    public init(id: Int64, side: Side, state: State, at: Date, device: String) {
        self.id = id
        self.side = side
        self.state = state
        self.at = at
        self.device = device
    }

    enum CodingKeys: String, CodingKey {
        case id, side, state, device
        case at = "atMs"
    }
}

public extension [PresenceLabel] {
    /// The newest label on each side, from a list in any order.
    func latest(on side: Side) -> PresenceLabel? {
        filter { $0.side == side }.max { ($0.at, $0.id) < ($1.at, $1.id) }
    }
}
