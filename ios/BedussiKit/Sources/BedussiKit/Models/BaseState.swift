/// The adjustable Base. Angles are degrees above flat.
public struct BaseState: Codable, Equatable, Sendable {
    public var targetHead: Double
    public var targetFeet: Double
    public var head: Double
    public var feet: Double

    public init(targetHead: Double = 0, targetFeet: Double = 0, head: Double = 0, feet: Double = 0) {
        self.targetHead = targetHead
        self.targetFeet = targetFeet
        self.head = head
        self.feet = feet
    }

    public var isMoving: Bool {
        head != targetHead || feet != targetFeet
    }

    public var isFlat: Bool {
        targetHead == 0 && targetFeet == 0
    }
}
