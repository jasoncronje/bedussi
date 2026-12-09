/// Thermal state of one side.
public struct SideState: Codable, Equatable, Sendable {
    public var isOn: Bool
    public var targetLevel: Int
    public var currentLevel: Int

    public init(isOn: Bool = false, targetLevel: Int = 0, currentLevel: Int = 0) {
        self.isOn = isOn
        self.targetLevel = targetLevel
        self.currentLevel = currentLevel
    }
}
