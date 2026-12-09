import Foundation

/// Every change the app can ask the hub to make.
public enum HubCommand: Equatable, Sendable {
    case setMode(BedMode)
    case setPower(Zone, isOn: Bool)
    case setLevel(Zone, level: Int)
    case prime

    case renameProfile(Side, name: String)
    case setDaySchedule(Side, Weekday, DaySchedule)

    case saveAlarm(Side, Alarm)
    case deleteAlarm(Side, id: UUID)
    /// Rings the alarm now, without touching its schedule.
    case previewAlarm(Side, id: UUID)
    case snoozeAlarm(id: UUID)
    case stopAlarm(id: UUID)

    case moveBase(head: Double, feet: Double)
    case savePreset(Side, BasePreset)
    case deletePreset(Side, id: UUID)

    case setVolume(Int)
    /// `minutes` is the sleep timer. Nil plays until stopped.
    case playSound(id: String, minutes: Int?)
    case stopSound
}
