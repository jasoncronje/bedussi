/// The two patterns `frank` accepts in an alarm payload.
public enum VibrationPattern: String, Codable, CaseIterable, Sendable, Identifiable {
    case double
    case rise

    public var id: Self { self }
}
