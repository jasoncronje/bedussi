/// What one set of controls drives: a single side, or both sides together
/// when one sleeper uses the whole bed.
public enum Zone: String, Codable, CaseIterable, Sendable, Identifiable {
    case left
    case right
    case both

    public var id: Self { self }

    public var sides: [Side] {
        switch self {
        case .left: [.left]
        case .right: [.right]
        case .both: [.left, .right]
        }
    }

    /// The side whose profile (schedule, alarms, presets, sleep data) this zone uses.
    public var profileSide: Side {
        self == .right ? .right : .left
    }
}
