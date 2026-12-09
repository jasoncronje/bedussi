/// PRD 5.1: the four ways the bed can be used.
public enum BedMode: String, Codable, CaseIterable, Sendable, Identifiable {
    case leftOnly
    case rightOnly
    case oneSleeper
    case twoSleepers

    public var id: Self { self }

    public var zones: [Zone] {
        switch self {
        case .leftOnly: [.left]
        case .rightOnly: [.right]
        case .oneSleeper: [.both]
        case .twoSleepers: [.left, .right]
        }
    }
}
