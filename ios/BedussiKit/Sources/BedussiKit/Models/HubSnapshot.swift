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
    /// Sounds made for alarms only, kept out of the sleep sounds.
    public var alarmTones: [Soundscape]
    public var profiles: [Profile]
    public var activeAlarms: [ActiveAlarm]
    /// Keep the mode with the alarms, even while the connection recovers.
    public var isControlling: Bool?
    public var timeZone: String?
    var skippedAlarms: [SkippedAlarm]?
    /// The first live ring without a saved alarm or nap owner. Only Stop applies.
    public var unmatchedRing: RingingAlarm?
    /// Whether the hub moves the Base at bedtime and flattens it after an
    /// alarm, as each profile's `base` asks. Nil means it does (the demo
    /// bed); a hub that does not store presets yet says false.
    public var runsBaseSchedule: Bool?
    /// What tap gestures do on each side. Nil from a hub that doesn't serve them.
    public var taps: TapSettings?
    /// Priming once a day. Nil from a hub that doesn't do it.
    public var dailyPrime: DailyPrime?
    /// Starting nights early. Nil from a hub older than it.
    public var nightStart: NightStart?
    /// Left, right: what each side's running profile runs now. Nil from a
    /// hub that doesn't serve it; the app then goes by the clock.
    public var runningStages: [RunningStage?]?
    /// The Base and speaker this bed has, and whether they're connected.
    /// Nil from a hub older than accessory tracking (and the demo bed).
    public var accessories: Accessories?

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
        alarmTones: [Soundscape] = [],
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
        self.alarmTones = alarmTones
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

    /// What an alarm can play: the built-in alarm tones, then Chimes.
    /// Custom tones are apart, in `customTones`.
    public var alarmSounds: [Soundscape] {
        alarmTones.filter { !$0.isCustom } + soundscapes.filter { $0.id == "chimes" }
    }

    /// Alarm tones added from a phone.
    public var customTones: [Soundscape] {
        alarmTones.filter(\.isCustom)
    }

    /// A sound's name from either list, if the hub lists it.
    public func soundName(_ id: String) -> String? {
        (alarmTones + soundscapes).first { $0.id == id }?.name
    }

    /// The Base was seen before but isn't connected now.
    public var baseIsOffline: Bool { accessories?.base.isOffline ?? false }
    /// The speaker was seen before but isn't connected now.
    public var speakerIsOffline: Bool { accessories?.speaker.isOffline ?? false }

    /// The preset the Base is at or moving to, if any.
    public var currentPreset: BasePreset? {
        presets.first { $0.head == base.targetHead && $0.feet == base.targetFeet }
    }
}
