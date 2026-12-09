import Foundation

/// Everything the app needs to draw the bed, as one value the hub pushes on every change.
public struct HubSnapshot: Codable, Equatable, Sendable {
    public var hubName: String
    public var hubVersion: String
    public var mode: BedMode
    public var left: SideState
    public var right: SideState
    public var limits: TemperatureLimits
    public var isPriming: Bool
    public var hasWater: Bool
    public var base: BaseState
    public var baseLimits: BaseLimits
    public var speaker: SpeakerState
    public var soundscapes: [Soundscape]
    public var leftProfile: Profile
    public var rightProfile: Profile
    public var activeAlarms: [ActiveAlarm]

    public init(
        hubName: String,
        hubVersion: String,
        mode: BedMode = .twoSleepers,
        left: SideState = SideState(),
        right: SideState = SideState(),
        limits: TemperatureLimits = TemperatureLimits(),
        isPriming: Bool = false,
        hasWater: Bool = true,
        base: BaseState = BaseState(),
        baseLimits: BaseLimits = BaseLimits(),
        speaker: SpeakerState = SpeakerState(),
        soundscapes: [Soundscape] = [],
        leftProfile: Profile,
        rightProfile: Profile,
        activeAlarms: [ActiveAlarm] = []
    ) {
        self.hubName = hubName
        self.hubVersion = hubVersion
        self.mode = mode
        self.left = left
        self.right = right
        self.limits = limits
        self.isPriming = isPriming
        self.hasWater = hasWater
        self.base = base
        self.baseLimits = baseLimits
        self.speaker = speaker
        self.soundscapes = soundscapes
        self.leftProfile = leftProfile
        self.rightProfile = rightProfile
        self.activeAlarms = activeAlarms
    }

    public subscript(side: Side) -> SideState {
        get { side == .left ? left : right }
        set {
            if side == .left { left = newValue } else { right = newValue }
        }
    }

    public subscript(profile side: Side) -> Profile {
        get { side == .left ? leftProfile : rightProfile }
        set {
            if side == .left { leftProfile = newValue } else { rightProfile = newValue }
        }
    }

    /// The state shown for a zone. With both sides linked, the left side speaks for both.
    public func state(of zone: Zone) -> SideState {
        self[zone.profileSide]
    }

    /// The sides whose profiles are in use in the current mode.
    public var profileSides: [Side] {
        mode.zones.map(\.profileSide)
    }
}
