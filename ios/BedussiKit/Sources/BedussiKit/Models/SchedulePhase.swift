import Foundation

/// A temperature change partway through the night.
public struct SchedulePhase: Codable, Equatable, Sendable, Identifiable {
    public var id: UUID
    public var start: TimeOfDay
    public var level: Int

    public init(id: UUID = UUID(), start: TimeOfDay, level: Int) {
        self.id = id
        self.start = start
        self.level = level
    }
}
