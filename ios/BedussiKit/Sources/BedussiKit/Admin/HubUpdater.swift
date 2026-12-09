import Foundation

/// What the phone has to offer the hub after a check.
public enum UpdateOffer: Equatable, Sendable {
    /// Nothing newer than the hub runs. `newest` is the newest release seen, if any.
    case upToDate(newest: String?)
    case available(AvailableRelease)
    /// Newer, but it needs a newer app (`minAppVersion`) to drive it.
    case needsNewerApp(AvailableRelease)
}

/// Where an install stands, for the screen.
public enum UpdateStep: Equatable, Sendable {
    case downloading
    case sending
    case switching
    /// The hub restarts onto the new version and confirms it, or goes back by itself.
    case waiting
}

/// Runs an update the way docs/API.md (Updates) lays it out: the phone
/// downloads and checks the release, hands it to the hub, and follows the
/// switch until the hub confirms it or rolls back. It never starts an
/// install on its own; the caller does, after the person says yes.
public struct HubUpdater: Sendable {
    public let admin: any HubAdmin
    public let source: any ReleaseSource
    /// This app's `CFBundleShortVersionString`.
    public let appVersion: String
    public var pollInterval: Duration = .seconds(3)
    /// How long to follow a switch: the hub's own deadline is 90 s.
    public var timeout: Duration = .seconds(120)

    public init(admin: any HubAdmin, source: any ReleaseSource, appVersion: String) {
        self.admin = admin
        self.source = source
        self.appVersion = appVersion
    }

    /// Decides what to offer: only a release newer than the hub's version,
    /// and only if this app is new enough to drive it.
    public static func offer(_ release: AvailableRelease?, hubVersion: String, appVersion: String) -> UpdateOffer {
        guard let release, let newest = release.manifest.releaseVersion else { return .upToDate(newest: nil) }
        if let running = ReleaseVersion(hubVersion) {
            // A local build holds code at least as new as the release of
            // its own version, so only a later version replaces it.
            let floor = running.isDev ? ReleaseVersion(running.core)! : running
            if newest <= floor { return .upToDate(newest: newest.description) }
        }
        if let needed = ReleaseVersion(release.manifest.minAppVersion), let app = ReleaseVersion(appVersion), app < needed {
            return .needsNewerApp(release)
        }
        return .available(release)
    }

    public func check(_ status: HubUpdateStatus) async throws -> UpdateOffer {
        Self.offer(try await source.newest(for: status.channel), hubVersion: status.version, appVersion: appVersion)
    }

    /// Downloads `release`, checks it, sends it to the hub and installs it,
    /// then waits for the outcome. Returns how the switch ended.
    public func install(_ release: AvailableRelease, progress: @Sendable (UpdateStep) async -> Void) async throws -> HubUpdateStatus.Last? {
        await progress(.downloading)
        let binary = try await source.download(release)
        guard release.manifest.matches(binary) else {
            throw HubError.rejected("The download doesn't match the release's size and checksum. Nothing was installed.")
        }
        await progress(.sending)
        let received = try await admin.uploadPackage(binary)
        guard received.lowercased() == release.manifest.sha256.lowercased() else {
            throw HubError.rejected("The hub received a different file. Nothing was installed.")
        }
        await progress(.switching)
        try await admin.install(manifest: release.manifestData)
        await progress(.waiting)
        return try await waitForSwitch()
    }

    /// Goes back to the version before, under the same guard.
    public func rollback(progress: @Sendable (UpdateStep) async -> Void) async throws -> HubUpdateStatus.Last? {
        await progress(.switching)
        try await admin.rollback()
        await progress(.waiting)
        return try await waitForSwitch()
    }

    /// Polls the hub until no switch is pending. The hub drops connections
    /// while it restarts, so failed polls are retried until the timeout.
    func waitForSwitch() async throws -> HubUpdateStatus.Last? {
        let clock = ContinuousClock()
        let end = clock.now.advanced(by: timeout)
        while clock.now < end {
            try await Task.sleep(for: pollInterval)
            if let status = try? await admin.updateStatus(), status.pending == nil {
                return status.last
            }
        }
        throw HubError.unreachable("The hub hasn't finished switching after 2 minutes. It goes back to the previous version by itself if the new one doesn't start.")
    }
}
