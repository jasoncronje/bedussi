/// One half of the bed, as seen lying on it.
public enum Side: String, Codable, CaseIterable, Sendable, Identifiable {
    case left
    case right

    public var id: Self { self }
}
