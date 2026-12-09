import Foundation

/// The app's only way to reach a hub. The real network client and the
/// simulated hub both conform, so every screen works against either.
public protocol HubClient: Sendable {
    /// The current state first, then a new value after every change.
    func snapshots() async -> AsyncStream<HubSnapshot>
    func send(_ command: HubCommand) async throws
    /// Most recent night first.
    func nights(for side: Side) async throws -> [NightSummary]

    // Presence labels (`docs/API.md`, Presence labels). They change nothing on the bed.

    /// Most recent first.
    func presenceLabels(limit: Int) async throws -> [PresenceLabel]
    /// Labels `side` as `state` now, on the hub's clock.
    func addPresenceLabel(side: Side, state: PresenceLabel.State) async throws -> PresenceLabel
    func removePresenceLabel(id: Int64) async throws

    // Custom alarm tones (`docs/API.md`, `/v1/sounds`).

    /// Adds `audio` (a whole audio file) as an alarm tone called `name`.
    /// `progress` hears how much of the file has been sent (0 to 1); the hub
    /// then converts it before this returns.
    func addTone(_ audio: Data, name: String, progress: @escaping @Sendable (Double) -> Void) async throws -> Soundscape
    func renameTone(id: String, name: String) async throws
    func removeTone(id: String) async throws
}

extension HubClient {
    public func addTone(_ audio: Data, name: String) async throws -> Soundscape {
        try await addTone(audio, name: name) { _ in }
    }
}
