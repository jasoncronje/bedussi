/// A sound the speaker can loop, or play as an alarm.
public struct Soundscape: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var name: String
    public var symbol: String
    /// A tone added from a phone, which can be renamed or deleted.
    public var isCustom: Bool

    public init(id: String, name: String, symbol: String, isCustom: Bool = false) {
        self.id = id
        self.name = name
        self.symbol = symbol
        self.isCustom = isCustom
    }

    private enum CodingKeys: String, CodingKey {
        case id, name, symbol
        case isCustom = "custom"
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        symbol = try c.decode(String.self, forKey: .symbol)
        isCustom = try c.decodeIfPresent(Bool.self, forKey: .isCustom) ?? false
    }
}
