/// Everything that belongs to one sleeper (PRD 5.2).
public struct Profile: Codable, Equatable, Sendable {
    public var name: String
    public var schedule: WeeklySchedule
    public var alarms: [Alarm]
    public var presets: [BasePreset]

    public init(name: String, schedule: WeeklySchedule = WeeklySchedule(), alarms: [Alarm] = [], presets: [BasePreset] = []) {
        self.name = name
        self.schedule = schedule
        self.alarms = alarms
        self.presets = presets
    }
}
