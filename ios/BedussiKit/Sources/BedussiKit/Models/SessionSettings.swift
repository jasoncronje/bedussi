import Foundation

/// The rules that turn presence into nights and naps, one set for the whole
/// bed (`docs/SESSIONS.md`, Settings).
public struct SessionSettings: Codable, Equatable, Sendable {
    /// What happens to past sessions when a rule changes.
    public enum OnChange: String, Codable, Sendable, CaseIterable {
        /// Closed sessions stay; new ones use the new values.
        case forwardOnly
        /// Past sessions are worked out again from the stored sensor data.
        case rebuild
    }

    public static let shortestRange = 1...1440
    public static let nightRange = 1...1440
    public static let longExitRange = 15...720

    /// Sessions with less time in bed than this are dropped.
    public var shortestMinutes: Int
    /// At least this much time in bed is a night; less is a nap.
    public var nightMinutes: Int
    /// The longest exit that can join a session that is already a night.
    public var longExitMinutes: Int
    public var onChange: OnChange

    public init(shortestMinutes: Int = 15, nightMinutes: Int = 180, longExitMinutes: Int = 120, onChange: OnChange = .forwardOnly) {
        self.shortestMinutes = shortestMinutes
        self.nightMinutes = nightMinutes
        self.longExitMinutes = longExitMinutes
        self.onChange = onChange
    }
}

/// Which presence makes sessions (`docs/SESSIONS.md`, rule 2).
public enum BedMode: String, Codable, Sendable, CaseIterable {
    case twoSleepers, leftOnly, rightOnly, oneSleeper
}

/// The bed-mode setting: worked out from the profiles, or one mode.
public enum BedModeSetting: Codable, Hashable, Sendable {
    case auto
    case mode(BedMode)

    public init(from decoder: any Decoder) throws {
        let text = try decoder.singleValueContainer().decode(String.self)
        if text == "auto" {
            self = .auto
        } else if let mode = BedMode(rawValue: text) {
            self = .mode(mode)
        } else {
            throw DecodingError.dataCorrupted(.init(codingPath: decoder.codingPath, debugDescription: "unknown bed mode \(text)"))
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var value = encoder.singleValueContainer()
        switch self {
        case .auto: try value.encode("auto")
        case .mode(let mode): try value.encode(mode.rawValue)
        }
    }
}

/// How rebuilding sessions from the stored sensor data stands
/// (`docs/API.md`, Rebuilds and hindsight).
public struct SessionRebuild: Codable, Equatable, Sendable {
    /// One finished rebuild.
    public struct Run: Codable, Equatable, Sendable {
        /// `settings`, `manual` or `hindsight` (after a session closed).
        public var reason: String
        public var at: Date
        /// The time it covered.
        public var from: Date
        public var to: Date
        public var added: Int
        public var changed: Int
        public var removed: Int
        public var unchanged: Int
        /// Rebuilt sessions held back by a hand-edited, deleted or imported one.
        public var protected: Int
        /// Why it rebuilt nothing, ready to show.
        public var error: String?

        public init(
            reason: String, at: Date, from: Date, to: Date,
            added: Int = 0, changed: Int = 0, removed: Int = 0, unchanged: Int = 0, protected: Int = 0, error: String? = nil
        ) {
            self.reason = reason
            self.at = at
            self.from = from
            self.to = to
            self.added = added
            self.changed = changed
            self.removed = removed
            self.unchanged = unchanged
            self.protected = protected
            self.error = error
        }

        enum CodingKeys: String, CodingKey {
            case reason, added, changed, removed, unchanged, protected, error
            case at = "atMs"
            case from = "fromMs"
            case to = "toMs"
        }
    }

    public var running: Bool
    /// How far back the hub keeps the data a rebuild needs.
    public var retentionDays: Int
    /// The last rebuild since the hub started.
    public var last: Run?

    public init(running: Bool = false, retentionDays: Int = 30, last: Run? = nil) {
        self.running = running
        self.retentionDays = retentionDays
        self.last = last
    }
}

/// `GET /v1/sessions/settings`: the rules, the bed mode and the rebuild.
public struct SessionSettingsState: Codable, Equatable, Sendable {
    public var settings: SessionSettings
    public var bedMode: BedModeSetting
    /// What `auto` comes to now.
    public var bedModeInUse: BedMode
    public var rebuild: SessionRebuild

    public init(settings: SessionSettings = SessionSettings(), bedMode: BedModeSetting = .auto, bedModeInUse: BedMode = .twoSleepers, rebuild: SessionRebuild = SessionRebuild()) {
        self.settings = settings
        self.bedMode = bedMode
        self.bedModeInUse = bedModeInUse
        self.rebuild = rebuild
    }
}

/// `PUT /v1/sessions/settings`: only the fields set are sent and changed.
public struct SessionSettingsChange: Encodable, Equatable, Sendable {
    public var shortestMinutes: Int?
    public var nightMinutes: Int?
    public var longExitMinutes: Int?
    public var onChange: SessionSettings.OnChange?
    public var bedMode: BedModeSetting?

    public init(shortestMinutes: Int? = nil, nightMinutes: Int? = nil, longExitMinutes: Int? = nil, onChange: SessionSettings.OnChange? = nil, bedMode: BedModeSetting? = nil) {
        self.shortestMinutes = shortestMinutes
        self.nightMinutes = nightMinutes
        self.longExitMinutes = longExitMinutes
        self.onChange = onChange
        self.bedMode = bedMode
    }

    /// Whether a rule changes, which is what can start a rebuild.
    public var changesRules: Bool {
        shortestMinutes != nil || nightMinutes != nil || longExitMinutes != nil
    }
}
