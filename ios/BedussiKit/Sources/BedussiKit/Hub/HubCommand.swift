import Foundation

/// Every change the app can ask the hub to make.
public enum HubCommand: Equatable, Sendable {
    /// How long Snooze waits, on the hub and in the demo bed.
    public static let snoozeMinutes = 9
    /// How long one preview rings: as long as a real alarm vibrates. The
    /// app sends it again to play on, and `stopPreview` ends it.
    public static let previewSeconds = 180

    case setPower(Zone, isOn: Bool)

    /// The hub applies the scheduled bedtime level on power-on. Only later phases need a second command.
    public static func powerOn(_ profile: Profile, phase: NightPhase?) -> [HubCommand] {
        let power = HubCommand.setPower(profile.zone, isOn: true)
        guard let phase, phase != .bedtime else { return [power] }
        return [power, .setLevel(profile.zone, level: profile.night[phase])]
    }

    case setLevel(Zone, level: Int)
    /// Runs the zone at its coldest for a while, then hands back to the night.
    case coolFast(Zone, minutes: Int)
    case prime
    /// Primes once a day at `time`, in the bed's time zone, or stops doing so.
    case setDailyPrime(enabled: Bool, time: TimeOfDay)
    /// Starts nights early when the sleeper goes to bed before bedtime, or
    /// only logs when it would have.
    case setNightStart(NightStart.Mode)

    case saveProfile(Profile)
    case claimProfile(Profile, conflicts: [ConfirmedOwner])

    public struct ConfirmedOwner: Encodable, Hashable, Sendable {
        public let id: UUID
        public let revision: String

        init(_ profile: Profile) throws {
            guard let revision = profile.revision, !revision.isEmpty else {
                throw HubError.rejected("Update the hub before switching profiles on an occupied side.")
            }
            self.id = profile.id
            self.revision = revision
        }
    }

    public static func claim(_ profile: Profile, pausing owners: [Profile], isNew: Bool = false) throws -> HubCommand {
        guard !owners.isEmpty else { return .saveProfile(profile) }
        if !isNew, (profile.revision ?? "").isEmpty {
            throw HubError.rejected("Update the hub and reopen the profile before switching sides.")
        }
        return .claimProfile(profile, conflicts: try owners.map(ConfirmedOwner.init))
    }

    case deleteProfile(id: UUID)
    case startNap(profileID: UUID, minutes: Int)
    case cancelNap(profileID: UUID)

    /// Rings `alarm`'s vibration and sound on `zone` for `previewSeconds`,
    /// then stops by itself. Replaces a preview in progress. The alarm need
    /// not be saved.
    case previewAlarm(Alarm, zone: Zone)
    /// Ends a preview now. Nothing happens if none is playing.
    case stopPreview
    /// Stops the ringing alarm and rings it again after `snoozeMinutes`.
    case snoozeAlarm(id: UUID)
    /// Stops the alarm, ringing or snoozed.
    case stopAlarm(id: UUID)
    /// Stops one live alarm by its original hub ID.
    case stopHubAlarm(id: String)

    case moveBase(head: Double, feet: Double)
    case savePreset(BasePreset)
    case deletePreset(id: UUID)

    case setVolume(Int)
    /// `minutes` is the sleep timer. Nil plays until stopped.
    case playSound(id: String, minutes: Int?)
    case stopSound
    /// Experimental: Endel's soundscapes on the speaker.
    case setEndel(Bool)

    /// What `gesture` does on `side`. Nil clears it.
    case setTapAction(Side, BedGesture, TapAction?)
}
