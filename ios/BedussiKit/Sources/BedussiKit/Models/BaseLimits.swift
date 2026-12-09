/// Largest angles the Base accepts. The defaults are placeholders: the real
/// travel has not been decoded from the Bluetooth capture yet.
public struct BaseLimits: Codable, Equatable, Sendable {
    public var maxHead: Double
    public var maxFeet: Double

    public init(maxHead: Double = 60, maxFeet: Double = 45) {
        self.maxHead = maxHead
        self.maxFeet = maxFeet
    }
}
