import Foundation

/// When the Base moves without being asked.
public struct BaseAutomation: Codable, Equatable, Sendable {
    public var movesAtBedtime: Bool
    public var bedtimePresetID: UUID?
    public var flatAfterAlarm: Bool

    public init(movesAtBedtime: Bool = false, bedtimePresetID: UUID? = nil, flatAfterAlarm: Bool = false) {
        self.movesAtBedtime = movesAtBedtime
        self.bedtimePresetID = bedtimePresetID
        self.flatAfterAlarm = flatAfterAlarm
    }
}
