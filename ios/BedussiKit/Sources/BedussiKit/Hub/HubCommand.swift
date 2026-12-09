import Foundation

/// Every change the app can ask the hub to make.
public enum HubCommand: Equatable, Sendable {
    case setPower(Zone, isOn: Bool)
    case setLevel(Zone, level: Int)
    /// Runs the zone at its coldest for a while, then hands back to the night.
    case coolFast(Zone, minutes: Int)
    case prime

    /// Adds the profile, or replaces the one with the same id. A profile that takes
    /// a side pauses any other profile on it.
    case saveProfile(Profile)
    case deleteProfile(id: UUID)
    case startNap(profileID: UUID, minutes: Int)
    case cancelNap(profileID: UUID)

    /// Rings the alarm now, without touching its schedule.
    case previewAlarm(profileID: UUID, id: UUID)
    case snoozeAlarm(id: UUID)
    case stopAlarm(id: UUID)

    case moveBase(head: Double, feet: Double)
    case savePreset(BasePreset)
    case deletePreset(id: UUID)

    case setVolume(Int)
    /// `minutes` is the sleep timer. Nil plays until stopped.
    case playSound(id: String, minutes: Int?)
    case stopSound
}
