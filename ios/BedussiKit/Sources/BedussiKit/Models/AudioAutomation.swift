/// What the speaker plays at bedtime without being asked.
public struct AudioAutomation: Codable, Equatable, Sendable {
    public var playsAtBedtime: Bool
    public var soundID: String?
    /// The sleep timer. 0 is "Never": it plays until stopped.
    public var minutes: Int

    public init(playsAtBedtime: Bool = false, soundID: String? = nil, minutes: Int = 30) {
        self.playsAtBedtime = playsAtBedtime
        self.soundID = soundID
        self.minutes = minutes
    }

    /// The sleep timer to send with `playSound`: nil plays until stopped.
    public var timerMinutes: Int? { minutes > 0 ? minutes : nil }
}
