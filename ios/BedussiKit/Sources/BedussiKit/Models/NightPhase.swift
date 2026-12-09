/// The three parts of a night, each with its own temperature.
public enum NightPhase: String, Codable, CaseIterable, Sendable, Identifiable {
    case bedtime
    case night
    case dawn

    public var id: Self { self }
}
