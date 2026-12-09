import Foundation

public struct BasePreset: Codable, Equatable, Sendable, Identifiable {
    public var id: UUID
    public var name: String
    public var head: Double
    public var feet: Double

    public init(id: UUID = UUID(), name: String, head: Double, feet: Double) {
        self.id = id
        self.name = name
        self.head = head
        self.feet = feet
    }
}
