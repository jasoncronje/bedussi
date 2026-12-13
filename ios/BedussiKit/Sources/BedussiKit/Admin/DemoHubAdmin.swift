import Foundation

/// The demo bed's admin side: a made-up hub with a log, two other phones
/// and an update waiting, so the screens can be tried without a hub.
public actor DemoHubAdmin: HubAdmin {
    private var status: HubUpdateStatus
    private var phones: [HubDevice]
    private var package: Data?
    private var started: Date
    private let switchTime: Duration

    public init(now: Date = .now, switchTime: Duration = .seconds(4)) {
        status = HubUpdateStatus(
            version: "0.2.0", channel: .stable, previous: "0.1.0",
            last: .init(result: "installed", kind: "install", from: "0.1.0", to: "0.2.0", at: now.addingTimeInterval(-6 * 86_400))
        )
        phones = [
            HubDevice(id: "d1", name: "Alex's iPhone", created: now.addingTimeInterval(-20 * 86_400), lastSeen: now),
            HubDevice(id: "d2", name: "Sam's iPhone", created: now.addingTimeInterval(-19 * 86_400), lastSeen: now.addingTimeInterval(-3 * 3600)),
            HubDevice(id: "d3", name: "Mac", created: now.addingTimeInterval(-21 * 86_400), lastSeen: now.addingTimeInterval(-9 * 86_400)),
        ]
        started = now.addingTimeInterval(-(3 * 86_400 + 4 * 3600))
        self.switchTime = switchTime
    }

    public func logs(lines: Int) async throws -> HubLogs {
        let now = Date.now
        let sample = [
            "bedussi-hub \(status.version) (Control mode) on https://0.0.0.0:8790",
            "frank connected",
            "schedule: Alex's night: bedtime, left to -3",
            "presence: left in bed (calibrated)",
            "base: head 0°, feet 0°",
            "store: wrote 12 buckets",
            "schedule: Alex's night: night phase, left to -5",
            "speaker: cannot connect to the Base speaker; retrying in 30 s",
            "speaker: connected",
            "store: pruned 8640 buckets older than 30 days",
            "schedule: dawn, left to +1",
        ]
        let text = sample.enumerated().map { index, line in
            let at = now.addingTimeInterval(Double(index - sample.count) * 431)
            return "\(at.formatted(.iso8601)) pod bedussi-hub[812]: \(line)"
        }
        return HubLogs(
            lines: Array(text.suffix(lines)), version: status.version, mode: "control",
            startedAt: started, hubNow: now, frank: .init(up: true, connected: true, lastHeartbeat: now.addingTimeInterval(-1))
        )
    }

    public func storage() async throws -> HubStorage {
        HubStorage(retentionDays: 30, stats: .init(
            buckets: 155_520, oldest: Date.now.addingTimeInterval(-18 * 86_400), newest: .now, fileBytes: 37_400_000
        ), flash: .init(
            device: "mmcblk0", name: "PJ3032", maker: "Kingston", made: "2024-03", sizeBytes: 10_418_651_136,
            lifeA: 1, lifeB: 3, preEol: 1, wearStep: 3, level: .good,
            writtenBytes: 783_437_824, uptimeSecs: 190_987, writesPerDay: 354_000_000
        ))
    }

    public func restart() async throws {
        started = .now.addingTimeInterval(2)
    }

    public func devices() async throws -> HubDeviceList {
        HubDeviceList(devices: phones, you: "d1")
    }

    public func removeDevice(id: String) async throws {
        phones.removeAll { $0.id == id }
    }

    public func exportDatabase() async throws -> URL {
        throw HubError.rejected("The demo bed has no data to export.")
    }

    public func updateStatus() async throws -> HubUpdateStatus {
        if let pending = status.pending, pending.deadline <= .now {
            status.previous = pending.from
            status.version = pending.to
            status.last = .init(result: "installed", kind: pending.kind, from: pending.from, to: pending.to, at: .now)
            status.pending = nil
        }
        return status
    }

    public func setChannel(_ channel: ReleaseChannel) async throws -> HubUpdateStatus {
        status.channel = channel
        return status
    }

    public func uploadPackage(_ binary: Data) async throws -> String {
        package = binary
        return ReleaseManifest.sha256Hex(binary)
    }

    public func install(manifest: Data) async throws {
        let m = try JSONDecoder().decode(ReleaseManifest.self, from: manifest)
        guard let package, m.matches(package) else { throw HubError.rejected("upload the package first") }
        self.package = nil
        switchTo(m.version, kind: "install")
    }

    public func rollback() async throws {
        guard let previous = status.previous else { throw HubError.rejected("no previous version kept") }
        switchTo(previous, kind: "rollback")
    }

    private func switchTo(_ version: String, kind: String) {
        let seconds = Double(switchTime.components.seconds)
        status.pending = .init(kind: kind, from: status.version, to: version, deadline: .now.addingTimeInterval(seconds))
        started = .now.addingTimeInterval(seconds)
    }
}

/// A release source for the demo bed: one stable release newer than the
/// demo hub, and a nightly on top.
public struct DemoReleases: ReleaseSource {
    public init() {}

    static let binary = Data(count: 4_784_360)

    static func release(_ version: String, _ channel: ReleaseChannel, notes: String) -> AvailableRelease {
        let manifest = ReleaseManifest(
            version: version, channel: channel, file: "bedussi-hub-\(version)-aarch64-unknown-linux-musl",
            size: Int64(binary.count), sha256: ReleaseManifest.sha256Hex(binary),
            published: "2026-12-12T10:17:00Z", notes: notes
        )
        let encoder = JSONEncoder()
        let data = (try? encoder.encode(DemoManifest(manifest))) ?? Data()
        return AvailableRelease(manifest: manifest, manifestData: data, binaryURL: URL(string: "https://example.com/\(manifest.file)")!)
    }

    public func newest(for channel: ReleaseChannel) async throws -> AvailableRelease? {
        try await Task.sleep(for: .milliseconds(600))
        switch channel {
        case .stable:
            return Self.release("0.3.0", .stable, notes: "Alarms ring on the speaker.\nThe Base moves at bedtime from saved presets.\nLogs and restart from the app.")
        case .nightly:
            return Self.release("0.4.0-nightly.20261214", .nightly, notes: "Nightly build of main.")
        }
    }

    public func download(_ release: AvailableRelease) async throws -> Data {
        try await Task.sleep(for: .milliseconds(800))
        return Self.binary
    }
}

/// `ReleaseManifest` as JSON, for the demo's "downloaded" manifest.
private struct DemoManifest: Encodable {
    var name, version, channel, target, file, sha256, minAppVersion: String
    var size: Int64
    var published, notes: String?

    init(_ m: ReleaseManifest) {
        (name, version, channel, target, file, sha256, minAppVersion) = (m.name, m.version, m.channel.rawValue, m.target, m.file, m.sha256, m.minAppVersion)
        size = m.size
        published = m.published
        notes = m.notes
    }
}
