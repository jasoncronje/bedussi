/// Hard limits enforced by the hub (PRD 5.3). No client can exceed them.
public struct TemperatureLimits: Codable, Equatable, Sendable {
    public var minLevel: Int
    public var maxLevel: Int

    public init(minLevel: Int = -100, maxLevel: Int = 100) {
        self.minLevel = minLevel
        self.maxLevel = maxLevel
    }

    public var range: ClosedRange<Int> { minLevel...maxLevel }

    public func clamped(_ level: Int) -> Int {
        min(max(level, minLevel), maxLevel)
    }
}
