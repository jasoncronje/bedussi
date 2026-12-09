import Foundation

/// Everything the app needs to draw the bed, as one value the hub pushes on every change.
public struct HubSnapshot: Codable, Equatable, Sendable {
    public var hubName: String
    public var hubVersion: String
    public var left: SideState
    public var right: SideState
    public var limits: TemperatureLimits
    public var isPriming: Bool
    public var hasWater: Bool
    public var base: BaseState
    public var baseLimits: BaseLimits
    /// Base positions, shared by the whole bed.
    public var presets: [BasePreset]
    public var speaker: SpeakerState
    public var soundscapes: [Soundscape]
    public var profiles: [Profile]
    public var activeAlarms: [ActiveAlarm]
    /// Whether the hub moves the Base at bedtime and flattens it after an
    /// alarm, as each profile's `base` asks. Nil means it does (the demo
    /// bed); a hub that does not store presets yet says false.
    public var runsBaseSchedule: Bool?

    public init(
        hubName: String,
        hubVersion: String,
        left: SideState = SideState(),
        right: SideState = SideState(),
        limits: TemperatureLimits = TemperatureLimits(),
        isPriming: Bool = false,
        hasWater: Bool = true,
        base: BaseState = BaseState(),
        baseLimits: BaseLimits = BaseLimits(),
        presets: [BasePreset] = [],
        speaker: SpeakerState = SpeakerState(),
        soundscapes: [Soundscape] = [],
        profiles: [Profile] = [],
        activeAlarms: [ActiveAlarm] = []
    ) {
        self.hubName = hubName
        self.hubVersion = hubVersion
        self.left = left
        self.right = right
        self.limits = limits
        self.isPriming = isPriming
        self.hasWater = hasWater
        self.base = base
        self.baseLimits = baseLimits
        self.presets = presets
        self.speaker = speaker
        self.soundscapes = soundscapes
        self.profiles = profiles
        self.activeAlarms = activeAlarms
    }

    public subscript(side: Side) -> SideState {
        get { side == .left ? left : right }
        set {
            if side == .left { left = newValue } else { right = newValue }
        }
    }

    public func profile(_ id: UUID?) -> Profile? {
        profiles.first { $0.id == id }
    }

    /// The state shown for a zone. With the whole bed, the left side speaks for both.
    public func state(of zone: Zone) -> SideState {
        self[zone.profileSide]
    }

    /// The preset the Base is at or moving to, if any.
    public var currentPreset: BasePreset? {
        presets.first { $0.head == base.targetHead && $0.feet == base.targetFeet }
    }
}
