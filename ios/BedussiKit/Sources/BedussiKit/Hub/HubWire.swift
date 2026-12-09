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

    var hub: Hub?
    var limits: Limits?
    var left: Side?
    var right: Side?
    var water: Water?
    var frank: Frank?

    /// True when the hub runs the bed and accepts temperature commands.
    var isControlling: Bool { hub?.mode == "control" }

    /// Lays the hub's values over `snapshot`. What the hub does not serve yet
    /// (profiles, alarms, Base, speaker) stays as the app has it.
    func apply(to snapshot: inout HubSnapshot) {
        if let name = hub?.name { snapshot.hubName = name }
        if let version = hub?.version { snapshot.hubVersion = version }
        if let min = limits?.minLevel, let max = limits?.maxLevel, min <= max {
            snapshot.limits = TemperatureLimits(minLevel: min, maxLevel: max)
        }
        if let left { left.apply(to: &snapshot.left) }
        if let right { right.apply(to: &snapshot.right) }
        snapshot.isPriming = water?.isPriming ?? false
        if let hasWater = water?.hasWater { snapshot.hasWater = hasWater }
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

    /// Nil for commands the hub does not run yet.
    init?(_ command: HubCommand) {
        switch command {
        case .setLevel(let zone, let level):
            self.init(type: "setLevel", zone: zone.rawValue, level: level)
        case .setPower(let zone, let isOn):
            self.init(type: "setPower", zone: zone.rawValue, isOn: isOn)
        case .prime:
            self.init(type: "prime")
        default:
            return nil
        }
    }

    init(type: String, zone: String? = nil, level: Int? = nil, isOn: Bool? = nil) {
        self.type = type
        self.zone = zone
        self.level = level
        self.isOn = isOn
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
}
