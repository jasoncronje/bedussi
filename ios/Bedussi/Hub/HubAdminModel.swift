import BedussiKit
import Foundation
import Observation

/// The hub's admin side for Settings: status, updates, logs, phones and
/// export (PRD 5.13, 5.16). Nothing installs unless `install` is called,
/// which the screen does only after the person confirms.
@Observable
final class HubAdminModel {
    enum Install: Equatable {
        case running(target: String, step: UpdateStep, isRollback: Bool)
        case finished(HubUpdateStatus.Last?)
        case failed(String)
    }

    let isDemo: Bool
    private let admin: any HubAdmin
    private let updater: HubUpdater

    private(set) var update: HubUpdateStatus?
    private(set) var logs: HubLogs?
    /// The phone's clock when `logs` arrived, to compare with the hub's.
    private(set) var logsReceivedAt: Date?
    private(set) var storage: HubStorage?
    private(set) var devices: HubDeviceList?
    private(set) var offer: UpdateOffer?
    private(set) var checkedAt: Date?
    private(set) var isChecking = false
    private(set) var checkError: String?
    private(set) var install: Install?
    private(set) var isRestarting = false
    /// False on a hub too old for the logs route; false for updates on one
    /// too old for the update routes (it updates from the Mac once).
    private(set) var hasLogs = true
    private(set) var hasUpdates = true
    var errorMessage: String?

    /// GitHub allows 60 requests an hour per address; check a few times a day.
    static let checkInterval: TimeInterval = 6 * 3600

    init(client: any HubClient) {
        if let hub = client as? NetworkHub {
            admin = hub
            isDemo = false
            updater = HubUpdater(admin: hub, source: GitHubReleases(), appVersion: Self.appVersion)
        } else {
            let demo = DemoHubAdmin()
            admin = demo
            isDemo = true
            updater = HubUpdater(admin: demo, source: DemoReleases(), appVersion: Self.appVersion)
        }
    }

    static var appVersion: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.0.0"
    }

    var isShowingError: Bool {
        get { errorMessage != nil }
        set {
            if !newValue { errorMessage = nil }
        }
    }

    var isInstalling: Bool {
        if case .running = install { return true }
        return false
    }

    var availableRelease: AvailableRelease? {
        if case .available(let release) = offer { return release }
        return nil
    }

    /// How far the hub's clock is from this phone's, in seconds (positive: ahead).
    var clockOffset: TimeInterval? {
        guard let logs, let logsReceivedAt else { return nil }
        return logs.hubNow.timeIntervalSince(logsReceivedAt)
    }

    // MARK: Loading

    /// Status, storage and update state; then a check for a new release if
    /// the last one is old.
    func refresh() async {
        async let status: Void = loadStatus()
        async let stored: Void = loadStorage()
        async let updates: Void = loadUpdate()
        _ = await (status, stored, updates)
        if let checkedAt, Date.now.timeIntervalSince(checkedAt) < Self.checkInterval { return }
        await checkForUpdate()
    }

    /// For Settings: reads the update state and checks GitHub if the last
    /// check is old, so a waiting update shows on the hub's row.
    func checkIfDue() async {
        if update == nil { await loadUpdate() }
        if let checkedAt, Date.now.timeIntervalSince(checkedAt) < Self.checkInterval { return }
        await checkForUpdate()
    }

    func loadStatus() async {
        do {
            let received = Date.now
            logs = try await admin.logs(lines: 400)
            logsReceivedAt = received
            hasLogs = true
        } catch HubError.notFound {
            hasLogs = false
        } catch {
            if !isRestarting { errorMessage = error.localizedDescription }
        }
    }

    private func loadStorage() async {
        storage = try? await admin.storage()
    }

    private func loadUpdate() async {
        do {
            update = try await admin.updateStatus()
            hasUpdates = true
        } catch HubError.notFound {
            hasUpdates = false
        } catch {}
    }

    func checkForUpdate() async {
        guard let update, !isChecking, !isInstalling else { return }
        isChecking = true
        defer { isChecking = false }
        do {
            offer = try await updater.check(update)
            checkedAt = .now
            checkError = nil
        } catch {
            checkError = error.localizedDescription
        }
    }

    // MARK: Updates

    /// Installs `release` on the hub. Call only after the person agreed.
    func install(_ release: AvailableRelease) async {
        let target = release.manifest.version
        install = .running(target: target, step: .downloading, isRollback: false)
        do {
            let last = try await updater.install(release) { step in
                await MainActor.run { self.install = .running(target: target, step: step, isRollback: false) }
            }
            install = .finished(last)
        } catch {
            install = .failed(error.localizedDescription)
        }
        await loadUpdate()
        await loadStatus()
        if case .finished(let last) = install, last?.isRolledBack == false { offer = .upToDate(newest: last?.to) }
    }

    func rollback() async {
        guard let previous = update?.previous else { return }
        install = .running(target: previous, step: .switching, isRollback: true)
        do {
            let last = try await updater.rollback { step in
                await MainActor.run { self.install = .running(target: previous, step: step, isRollback: true) }
            }
            install = .finished(last)
        } catch {
            install = .failed(error.localizedDescription)
        }
        await loadUpdate()
        await loadStatus()
        offer = nil
        await checkForUpdate()
    }

    func dismissInstall() {
        install = nil
    }

    func setChannel(_ channel: ReleaseChannel) async {
        guard channel != update?.channel else { return }
        do {
            update = try await admin.setChannel(channel)
            offer = nil
            await checkForUpdate()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    // MARK: Restart, phones, export

    /// Restarts the hub program and waits until it answers again.
    func restart() async {
        isRestarting = true
        defer { isRestarting = false }
        let before = logs?.startedAt
        do {
            try await admin.restart()
        } catch {
            errorMessage = error.localizedDescription
            return
        }
        for _ in 0 ..< 20 {
            try? await Task.sleep(for: .seconds(2))
            await loadStatus()
            if let started = logs?.startedAt, started != before { break }
        }
    }

    func loadDevices() async {
        do {
            devices = try await admin.devices()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func remove(_ device: HubDevice) async {
        do {
            try await admin.removeDevice(id: device.id)
            devices?.devices.removeAll { $0.id == device.id }
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    /// The hub's database as a file to share, or nil after a failure.
    func export() async -> URL? {
        do {
            return try await admin.exportDatabase()
        } catch {
            errorMessage = error.localizedDescription
            return nil
        }
    }
}
