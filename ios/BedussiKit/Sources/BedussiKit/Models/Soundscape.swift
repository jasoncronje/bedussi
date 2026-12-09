/// A built-in sound the speaker can loop, or play as an alarm.
public struct Soundscape: Codable, Equatable, Sendable, Identifiable {
    public var id: String
    public var name: String
    public var symbol: String

    public init(id: String, name: String, symbol: String) {
        self.id = id
        self.name = name
        self.symbol = symbol
    }
}
