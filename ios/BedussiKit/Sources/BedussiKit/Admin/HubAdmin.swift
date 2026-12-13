import Foundation

/// The hub's admin side, for Settings (PRD 5.16): status and logs, a
/// restart, the paired phones, a copy of the data, and updates (PRD 5.13).
/// `NetworkHub` talks to the real hub; `DemoHubAdmin` stands in on the demo bed.
public protocol HubAdmin: Sendable {
    /// `GET /v1/logs`. Throws `HubError.notFound` on a hub too old to serve it.
    func logs(lines: Int) async throws -> HubLogs
    /// `GET /v1/storage`.
    func storage() async throws -> HubStorage
    /// `POST /v1/restart`: the hub program restarts about 2 s later. The bed
    /// keeps its setting meanwhile.
    func restart() async throws
    func devices() async throws -> HubDeviceList
    func removeDevice(id: String) async throws
    /// `GET /v1/export`: the whole database, saved to a temporary file.
    func exportDatabase() async throws -> URL
    func updateStatus() async throws -> HubUpdateStatus
    func setChannel(_ channel: ReleaseChannel) async throws -> HubUpdateStatus
    /// `PUT /v1/update/package`. Returns the SHA-256 the hub computed, hex.
    func uploadPackage(_ binary: Data) async throws -> String
    /// `POST /v1/update/install` with the manifest exactly as downloaded.
    func install(manifest: Data) async throws
    /// `POST /v1/update/rollback`.
    func rollback() async throws
}

public enum ReleaseChannel: String, Codable, CaseIterable, Identifiable, Sendable {
    case stable, nightly
    public var id: String { rawValue }
    public var name: String {
        switch self {
        case .stable: "Stable"
        case .nightly: "Nightly"
        }
    }
}

/// `GET /v1/logs`.
public struct HubLogs: Decodable, Equatable, Sendable {
    public var lines: [String]
    /// Why the hub could not read its journal, if it could not.
    public var journalError: String?
    public var version: String
    public var mode: String
    /// When the hub program started. Nil on a hub that does not know.
    public var startedAt: Date?
    /// The hub's clock when it answered.
    public var hubNow: Date
    public var frank: Frank

    public struct Frank: Decodable, Equatable, Sendable {
        /// frank's thermal subsystem reports up.
        public var up: Bool?
        /// Control mode: frank is connected to the hub.
        public var connected: Bool?
        public var lastHeartbeat: Date?

        public init(up: Bool? = nil, connected: Bool? = nil, lastHeartbeat: Date? = nil) {
            self.up = up
            self.connected = connected
            self.lastHeartbeat = lastHeartbeat
        }

        enum CodingKeys: String, CodingKey {
            case up, connected
            case lastHeartbeat = "heartbeatMs"
        }
    }

    public init(lines: [String], journalError: String? = nil, version: String, mode: String, startedAt: Date?, hubNow: Date, frank: Frank) {
        self.lines = lines
        self.journalError = journalError
        self.version = version
        self.mode = mode
        self.startedAt = startedAt
        self.hubNow = hubNow
        self.frank = frank
    }

    enum CodingKeys: String, CodingKey {
        case lines, journalError, version, mode, frank
        case startedAt = "startedMs"
        case hubNow = "nowMs"
    }

    /// The log as one text, for sharing.
    public var text: String {
        ((journalError.map { ["journal: \($0)"] } ?? []) + lines).joined(separator: "\n")
    }
}

/// `GET /v1/storage`.
public struct HubStorage: Decodable, Equatable, Sendable {
    public var retentionDays: Int
    public var stats: Stats

    public struct Stats: Decodable, Equatable, Sendable {
        public var buckets: Int
        public var oldest: Date?
        public var newest: Date?
        public var fileBytes: Int64

        public init(buckets: Int, oldest: Date?, newest: Date?, fileBytes: Int64) {
            self.buckets = buckets
            self.oldest = oldest
            self.newest = newest
            self.fileBytes = fileBytes
        }

        enum CodingKeys: String, CodingKey {
            case buckets, fileBytes
            case oldest = "oldestMs"
            case newest = "newestMs"
        }
    }

    /// How worn the hub's eMMC is. Nil where no chip reports it, and on
    /// hubs before 0.4.
    public var flash: Flash?

    /// The eMMC's own wear gauges (docs/API.md, `GET /v1/storage`).
    public struct Flash: Decodable, Equatable, Sendable {
        public enum Level: String, Decodable, Sendable {
            case good, aging, worn
        }

        public var device: String
        public var name: String?
        public var maker: String?
        /// Month made, `YYYY-MM`.
        public var made: String?
        public var sizeBytes: Int64
        /// 10% steps: 1...10 used up to that many tenths of rated life, 11 past it.
        public var lifeA: Int?
        public var lifeB: Int?
        /// Spare blocks: 1 normal, 2 warning, 3 urgent.
        public var preEol: Int?
        /// The worse of `lifeA` and `lifeB`.
        public var wearStep: Int?
        public var level: Level
        /// Since the hub booted.
        public var writtenBytes: Int64
        public var uptimeSecs: Int64
        public var writesPerDay: Int64?

        public init(
            device: String, name: String? = nil, maker: String? = nil, made: String? = nil, sizeBytes: Int64,
            lifeA: Int?, lifeB: Int?, preEol: Int?, wearStep: Int?, level: Level,
            writtenBytes: Int64, uptimeSecs: Int64, writesPerDay: Int64?
        ) {
            self.device = device
            self.name = name
            self.maker = maker
            self.made = made
            self.sizeBytes = sizeBytes
            self.lifeA = lifeA
            self.lifeB = lifeB
            self.preEol = preEol
            self.wearStep = wearStep
            self.level = level
            self.writtenBytes = writtenBytes
            self.uptimeSecs = uptimeSecs
            self.writesPerDay = writesPerDay
        }

        /// "10–20% used", "Past rated life".
        public var wearText: String {
            guard let step = wearStep, step > 0 else { return "–" }
            if step >= 11 { return "Past rated life" }
            return "\((step - 1) * 10)–\(step * 10)% used"
        }

        /// Spare blocks, then the write rate.
        public var detail: String {
            let spare: String? = switch preEol {
            case 3: "Spare blocks nearly gone"
            case 2: "Spare blocks running low"
            case 1: "Spare blocks normal"
            default: nil
            }
            let writes = writesPerDay.map { "\($0.formatted(.byteCount(style: .file))) a day" }
            return [spare, writes].compactMap { $0 }.joined(separator: " · ")
        }

        /// How full the bar is, 0...1.
        public var fraction: Double { Double(min(wearStep ?? 0, 10)) / 10 }
    }

    public init(retentionDays: Int, stats: Stats, flash: Flash? = nil) {
        self.retentionDays = retentionDays
        self.stats = stats
        self.flash = flash
    }
}

/// `GET /v1/devices`.
public struct HubDeviceList: Decodable, Equatable, Sendable {
    public var devices: [HubDevice]
    /// This phone's id.
    public var you: String

    public init(devices: [HubDevice], you: String) {
        self.devices = devices
        self.you = you
    }
}

public struct HubDevice: Decodable, Equatable, Identifiable, Sendable {
    public var id: String
    public var name: String
    public var created: Date
    public var lastSeen: Date?

    public init(id: String, name: String, created: Date, lastSeen: Date?) {
        self.id = id
        self.name = name
        self.created = created
        self.lastSeen = lastSeen
    }

    enum CodingKeys: String, CodingKey {
        case id, name
        case created = "createdMs"
        case lastSeen = "lastSeenMs"
    }
}

/// `GET /v1/update` (docs/API.md, Updates).
public struct HubUpdateStatus: Decodable, Equatable, Sendable {
    public var version: String
    public var channel: ReleaseChannel
    /// The version a rollback goes to; nil if none is kept.
    public var previous: String?
    /// A switch in progress.
    public var pending: Pending?
    /// How the last switch ended.
    public var last: Last?

    public struct Pending: Decodable, Equatable, Sendable {
        public var kind: String
        public var from: String
        public var to: String
        public var deadline: Date

        public init(kind: String, from: String, to: String, deadline: Date) {
            self.kind = kind
            self.from = from
            self.to = to
            self.deadline = deadline
        }

        enum CodingKeys: String, CodingKey {
            case kind, from, to
            case deadline = "deadlineMs"
        }
    }

    public struct Last: Decodable, Equatable, Sendable {
        /// `installed` or `rolledBack`.
        public var result: String
        /// `install` or `rollback`.
        public var kind: String
        public var from: String
        public var to: String
        public var at: Date
        public var reason: String?

        public var isRolledBack: Bool { result == "rolledBack" }

        public init(result: String, kind: String, from: String, to: String, at: Date, reason: String? = nil) {
            self.result = result
            self.kind = kind
            self.from = from
            self.to = to
            self.at = at
            self.reason = reason
        }

        enum CodingKeys: String, CodingKey {
            case result, kind, from, to, reason
            case at = "atMs"
        }
    }

    public init(version: String, channel: ReleaseChannel, previous: String?, pending: Pending? = nil, last: Last? = nil) {
        self.version = version
        self.channel = channel
        self.previous = previous
        self.pending = pending
        self.last = last
    }
}
