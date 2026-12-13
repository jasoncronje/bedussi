import Foundation

/// The hub's JSON, as `docs/API.md` describes it. Every value can be null
/// until the hub has seen its source.
struct WireState: Decodable, Equatable {
    struct Hub: Decodable, Equatable {
        var name: String?
        var version: String?
        var mode: String?
    }

    struct Limits: Decodable, Equatable {
        var minLevel: Int?
        var maxLevel: Int?
    }

    struct Side: Decodable, Equatable {
        var isOn: Bool?
        var targetLevel: Int?
        var currentLevel: Int?
        var secondsRemaining: Int?
        var targetC: Double?
        var waterC: Double?
    }

    struct Water: Decodable, Equatable {
        var hasWater: Bool?
        var isPriming: Bool?
        var needsPriming: Bool?
    }

    struct Frank: Decodable, Equatable {
        var up: Bool?
        var connected: Bool?
    }

    /// The adjustable Base, in the Eight Sleep app's units.
    struct Base: Decodable, Equatable {
        var connected: Bool?
        var head: Double?
        var feet: Double?
        var targetHead: Double?
        var targetFeet: Double?
        var maxHead: Double?
        var maxFeet: Double?
    }

    /// The Base's speaker and the sounds the hub can play on it.
    struct Speaker: Decodable, Equatable {
        var connected: Bool?
        var volume: Int?
        var playingId: String?
        var stopsAtMs: Double?
        var soundscapes: [Soundscape]?
        var alarmTones: [Soundscape]?
        var endel: Bool?
    }

    var hub: Hub?
    var limits: Limits?
    var left: Side?
    var right: Side?
    var water: Water?
    var frank: Frank?
    var base: Base?
    var speaker: Speaker?
    /// When the hub first heard from each accessory (Unix ms, nil if never).
    /// Nil from a hub older than accessory tracking.
    var accessories: AccessoriesSeen?

    struct AccessoriesSeen: Decodable, Equatable {
        var baseMs: Double?
        var speakerMs: Double?
    }
    /// The bed's IANA time zone, which the hub's schedules run in. Nil until a phone sets it.
    var timeZone: String?
    /// Stored and run by the hub. Empty until a phone saves one. A profile
    /// this app cannot read is left out rather than losing the whole state.
    var profiles: [Lossy<Profile>]?
    /// Left, then right: Cool fast runs until here (Unix ms).
    var coolFastUntilMs: [Double?]?
    /// The Base's presets, bed-wide. Nil from a hub older than 0.1.0's
    /// preset store: the app then keeps them on the phone. A preset this app
    /// cannot read is left out.
    var presets: [Lossy<BasePreset>]?
    /// Alarms ringing or snoozed. Nil from a hub that does not list them.
    var alarms: [Lossy<Alarm>]?
    var skippedAlarms: [Lossy<SkippedAlarm>]?
    /// Tap actions per side. Nil from a hub older than tap gestures.
    var taps: TapSettings?
    /// Priming once a day. Nil from a hub older than it.
    var dailyPrime: Prime?
    /// Early night starts. Nil from a hub older than them.
    var nightStart: WireNightStart?
    /// Left, right. Nil from a hub that doesn't serve them.
    var profileStages: [Lossy<WireStage>?]?

    struct WireNightStart: Decodable, Equatable {
        struct Early: Decodable, Equatable {
            var profileId: UUID
            var bedtimeMs: Double
            var startMs: Double
            var reason: NightStart.Reason
        }

        var mode: Lossy<NightStart.Mode>?
        var earlyStarts: [Lossy<Early>]?

        var value: NightStart {
            NightStart(
                mode: mode?.value ?? .shadow,
                earlyStarts: (earlyStarts ?? []).compactMap(\.value).map {
                    .init(
                        profileID: $0.profileId,
                        bedtime: Date(timeIntervalSince1970: $0.bedtimeMs / 1000),
                        start: Date(timeIntervalSince1970: $0.startMs / 1000),
                        reason: $0.reason
                    )
                }
            )
        }
    }

    struct WireStage: Decodable, Equatable {
        var stage: RunningStage.Stage
        var profileId: UUID
    }

    /// The daily prime setting and how the last day went.
    struct Prime: Decodable, Equatable {
        struct Last: Decodable, Equatable {
            var atMs: Double
            var outcome: DailyPrime.Outcome
            var reason: String?
        }

        var enabled: Bool?
        var time: TimeOfDay?
        /// Left out when this app cannot read it, such as a new outcome.
        var last: Lossy<Last>?

        var value: DailyPrime {
            var setting = DailyPrime()
            if let enabled { setting.enabled = enabled }
            if let time { setting.time = time }
            setting.last = last?.value.map {
                .init(at: Date(timeIntervalSince1970: $0.atMs / 1000), outcome: $0.outcome, reason: $0.reason)
            }
            return setting
        }
    }

    /// An alarm ringing or snoozed on the hub.
    struct Alarm: Decodable, Equatable {
        var id: String
        var isNap: Bool?
        var profileId: String?
        var sides: [BedussiKit.Side]?
        var startedAtMs: Double?
        var ringingUntilMs: Double?
        var snoozedUntilMs: Double?
    }

    /// True when the hub runs the bed and accepts temperature commands.
    var isControlling: Bool { hub?.mode == "control" }

    /// An explicit empty list clears the last profile. Older hubs can omit
    /// the list, and a newer profile format can make every entry unreadable.
    var readableProfiles: [Profile]? {
        guard let profiles else { return nil }
        let readable = profiles.compactMap(\.value)
        return profiles.isEmpty || !readable.isEmpty ? readable : nil
    }

    /// Lays the hub's values over `snapshot`. What the hub does not serve yet
    /// stays as the app has it.
    func apply(to snapshot: inout HubSnapshot) {
        if let name = hub?.name { snapshot.hubName = name }
        if let version = hub?.version { snapshot.hubVersion = version }
        if let min = limits?.minLevel, let max = limits?.maxLevel, min <= max {
            snapshot.limits = TemperatureLimits(minLevel: min, maxLevel: max)
        }
        if let left { left.apply(to: &snapshot.left) }
        if let right { right.apply(to: &snapshot.right) }
        if let coolFastUntilMs, coolFastUntilMs.count == 2 {
            snapshot.left.coolFastUntil = coolFastUntilMs[0].map { Date(timeIntervalSince1970: $0 / 1000) }
            snapshot.right.coolFastUntil = coolFastUntilMs[1].map { Date(timeIntervalSince1970: $0 / 1000) }
        }
        if let readableProfiles { snapshot.profiles = readableProfiles }
        if hub?.mode != nil { snapshot.isControlling = isControlling }
        snapshot.timeZone = timeZone
        snapshot.skippedAlarms = skippedAlarms?.compactMap(\.value)
        if let base { base.apply(to: &snapshot) }
        if let speaker { speaker.apply(to: &snapshot, seen: accessories?.speakerMs != nil) }
        if let accessories {
            snapshot.accessories = Accessories(
                base: .from(connected: base?.isThere == true ? true : base?.connected, seenMs: accessories.baseMs),
                speaker: .from(connected: speaker?.connected, seenMs: accessories.speakerMs)
            )
        }
        if snapshot.isControlling == false {
            snapshot.activeAlarms = []
            snapshot.unmatchedRing = nil
        } else if let alarms {
            Self.applyAlarms(alarms.compactMap(\.value), to: &snapshot)
        }
        if let taps { snapshot.taps = taps }
        if let dailyPrime { snapshot.dailyPrime = dailyPrime.value }
        if let nightStart { snapshot.nightStart = nightStart.value }
        if let profileStages, profileStages.count == 2 {
            snapshot.runningStages = profileStages.map { $0?.value.map { RunningStage(stage: $0.stage, profileID: $0.profileId) } }
        }
        snapshot.isPriming = water?.isPriming ?? false
        if let hasWater = water?.hasWater { snapshot.hasWater = hasWater }
    }
}

extension WireState {
    /// Nap alarms have a temporary ID. The hub supplies their owner directly.
    static func applyAlarms(_ alarms: [Alarm], to snapshot: inout HubSnapshot) {
        snapshot.activeAlarms = []
        snapshot.unmatchedRing = nil
        for alarm in alarms {
            guard !alarm.id.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                  alarm.id.lowercased() != "preview" else { continue }
            let id = UUID(uuidString: alarm.id)
            let isNap = alarm.isNap == true
            let declaredOwner = snapshot.profile(alarm.profileId.flatMap(UUID.init(uuidString:)))
            let owner = isNap ? declaredOwner : snapshot.profiles.first { $0.alarms.contains { $0.id == id } }
            let date = { (ms: Double) in Date(timeIntervalSince1970: ms / 1000) }
            let snoozed = alarm.snoozedUntilMs.map(date)
            let started = alarm.startedAtMs.map(date) ?? snoozed ?? .now
            let zone: Zone? = switch alarm.sides ?? [] {
            case [.left]: .left
            case [.right]: .right
            case [.left, .right], [.right, .left]: .both
            default: nil
            }
            let until = alarm.ringingUntilMs.map(date)
            if let id, let owner {
                snapshot.activeAlarms.append(ActiveAlarm(id: id, profileID: owner.id, startedAt: started,
                                                        snoozedUntil: snoozed, ringsUntil: until, isNap: isNap, zone: zone))
            } else if snoozed == nil, snapshot.unmatchedRing == nil, declaredOwner == nil {
                snapshot.unmatchedRing = RingingAlarm(id: alarm.id, profileID: nil, startedAt: started,
                                                      ringsUntil: until, isNap: isNap, zone: zone)
            }
        }
    }
}

extension WireState.Base {
    /// Whether there is a Base to move: connected (or not yet checked) and
    /// reporting where it is.
    var isThere: Bool { connected != false && head != nil }

    /// Nothing until the hub has heard from the Base.
    func apply(to snapshot: inout HubSnapshot) {
        if let maxHead, let maxFeet, maxHead > 0, maxFeet > 0 {
            snapshot.baseLimits = BaseLimits(maxHead: maxHead, maxFeet: maxFeet)
        }
        guard let head, let feet else { return }
        snapshot.base = BaseState(targetHead: targetHead ?? head, targetFeet: targetFeet ?? feet, head: head, feet: feet)
    }
}

extension WireState.Speaker {
    /// No sounds while a speaker the hub has never seen is away, which hides
    /// the Audio panel. One seen before keeps its sounds and shows offline;
    /// unknown (null) keeps what the hub lists.
    func apply(to snapshot: inout HubSnapshot, seen: Bool = false) {
        let hidden = connected == false && !seen
        snapshot.soundscapes = hidden ? [] : soundscapes ?? []
        snapshot.alarmTones = hidden ? [] : alarmTones ?? []
        snapshot.speaker = SpeakerState(
            volume: volume ?? snapshot.speaker.volume,
            playingID: playingId,
            stopsAt: stopsAtMs.map { Date(timeIntervalSince1970: $0 / 1000) },
            endel: endel
        )
    }
}

extension WireState.Side {
    func apply(to side: inout SideState) {
        side.isOn = isOn ?? false
        if let targetLevel { side.targetLevel = targetLevel }
        if let currentLevel { side.currentLevel = currentLevel }
    }
}

/// One command for `POST /v1/commands`.
struct WireCommand: Encodable, Equatable {
    var type: String
    var zone: String?
    var level: Int?
    var isOn: Bool?
    var minutes: Int?
    var id: String?
    var profileId: String?
    var profile: Profile?
    var conflicts: [HubCommand.ConfirmedOwner]?
    var timeZone: String?
    var head: Double?
    var feet: Double?
    var volume: Int?
    var preset: BasePreset?
    var alarmId: String?
    var vibrates: Bool?
    var vibrationIntensity: Int?
    var vibrationPattern: String?
    var soundID: String?
    var soundVolume: Int?
    var seconds: Int?
    var enabled: Bool?
    var gesture: String?
    var action: TapAction?
    var time: TimeOfDay?
    var mode: String?

    /// Nil for commands the hub does not run yet.
    init?(_ command: HubCommand) {
        switch command {
        case .setLevel(let zone, let level):
            self.init(type: "setLevel", zone: zone.rawValue, level: level)
        case .setPower(let zone, let isOn):
            self.init(type: "setPower", zone: zone.rawValue, isOn: isOn)
        case .coolFast(let zone, let minutes):
            self.init(type: "coolFast", zone: zone.rawValue, minutes: minutes)
        case .prime:
            self.init(type: "prime")
        case .setDailyPrime(let enabled, let time):
            self.init(type: "setDailyPrime")
            self.enabled = enabled
            self.time = time
        case .setNightStart(let mode):
            self.init(type: "setNightStart")
            self.mode = mode.rawValue
        case .saveProfile(let profile):
            self.init(type: "saveProfile", profile: profile)
        case .claimProfile(let profile, let conflicts):
            self.init(type: "claimProfile", profile: profile)
            self.conflicts = conflicts
        case .deleteProfile(let id):
            self.init(type: "deleteProfile", id: id.uuidString)
        case .startNap(let profileID, let minutes):
            self.init(type: "startNap", minutes: minutes, profileId: profileID.uuidString)
        case .cancelNap(let profileID):
            self.init(type: "cancelNap", profileId: profileID.uuidString)
        case .moveBase(let head, let feet):
            self.init(type: "moveBase")
            self.head = head
            self.feet = feet
        case .setVolume(let volume):
            self.init(type: "setVolume")
            self.volume = volume
        case .playSound(let id, let minutes):
            self.init(type: "playSound", minutes: minutes, id: id)
        case .stopSound:
            self.init(type: "stopSound")
        case .setEndel(let enabled):
            self.init(type: "setEndel")
            self.enabled = enabled
        case .setTapAction(let side, let gesture, let action):
            self.init(type: "setTapAction", zone: side.rawValue)
            self.gesture = gesture.rawValue
            self.action = action?.checked
        case .savePreset(let preset):
            self.init(type: "savePreset", preset: preset)
        case .deletePreset(let id):
            self.init(type: "deletePreset", id: id.uuidString)
        case .stopAlarm(let id):
            self.init(type: "stopAlarm")
            alarmId = id.uuidString
        case .stopHubAlarm(let id):
            guard !id.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
            self.init(type: "stopAlarm")
            alarmId = id
        case .stopPreview:
            self.init(type: "stopAlarm")
            alarmId = "preview"
        case .snoozeAlarm(let id):
            self.init(type: "snoozeAlarm", minutes: HubCommand.snoozeMinutes)
            alarmId = id.uuidString
        case .previewAlarm(let alarm, let zone):
            self.init(type: "previewAlarm", zone: zone.rawValue)
            vibrates = alarm.vibrates
            vibrationIntensity = alarm.vibrationIntensity
            vibrationPattern = alarm.vibrationPattern.rawValue
            soundID = alarm.soundID
            soundVolume = alarm.soundVolume
            seconds = HubCommand.previewSeconds
        }
    }

    init(
        type: String, zone: String? = nil, level: Int? = nil, isOn: Bool? = nil, minutes: Int? = nil,
        id: String? = nil, profileId: String? = nil, profile: Profile? = nil, timeZone: String? = nil,
        preset: BasePreset? = nil
    ) {
        self.type = type
        self.zone = zone
        self.level = level
        self.isOn = isOn
        self.minutes = minutes
        self.id = id
        self.profileId = profileId
        self.profile = profile
        self.timeZone = timeZone
        self.preset = preset
    }
}

/// The hub's JSON coders. Dates go over the wire as Unix milliseconds.
enum HubJSON {
    static var encoder: JSONEncoder {
        let encoder = JSONEncoder()
        encoder.dateEncodingStrategy = .millisecondsSince1970
        return encoder
    }

    static var decoder: JSONDecoder {
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .millisecondsSince1970
        return decoder
    }
}

/// Decodes to nil instead of failing.
struct Lossy<Value: Decodable & Equatable>: Decodable, Equatable {
    var value: Value?

    init(from decoder: any Decoder) throws {
        value = try? Value(from: decoder)
    }
}

struct WireError: Decodable {
    var error: String
}

struct WirePairReply: Decodable {
    var deviceId: String
    var token: String
}

struct WirePairBody: Encodable {
    var code: String
    var deviceName: String
}

struct WirePairingCode: Decodable {
    var url: String
    var shortCode: String?
}
