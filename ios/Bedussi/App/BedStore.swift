import BedussiKit
import Foundation
import Observation

/// The hub's latest state, and the one place commands leave the app from.
@Observable
final class BedStore {
    private(set) var snapshot: HubSnapshot?
    private(set) var nights: [Side: [NightSummary]] = [:]
    /// How the link to a real hub stands. Nil for the demo bed.
    private(set) var connection: HubConnection?
    var errorMessage: String?

    private let client: any HubClient

    init(client: any HubClient) {
        self.client = client
    }

    var isShowingError: Bool {
        get { errorMessage != nil }
        set {
            if !newValue { errorMessage = nil }
        }
    }

    /// Eight Sleep's software still runs the bed: the state is real, but the hub refuses bed commands.
    var isReadOnly: Bool {
        connection == .live(isControlling: false)
    }

    var isOffline: Bool {
        switch connection {
        case nil, .live: false
        default: true
        }
    }

    /// Whether temperature, nap and priming commands can reach the bed now.
    var canControl: Bool {
        !isReadOnly && !isOffline
    }

    /// Follows the hub until the surrounding task is cancelled.
    func run() async {
        try? FileManager.default.createDirectory(at: .applicationSupportDirectory, withIntermediateDirectories: true)
        async let connections: Void = followConnection()
        for await snapshot in await client.snapshots() {
            self.snapshot = snapshot
        }
        await connections
    }

    private func followConnection() async {
        guard let hub = client as? NetworkHub else { return }
        for await connection in await hub.connections() {
            self.connection = connection
        }
    }

    func send(_ command: HubCommand) {
        Task {
            do {
                try await client.send(command)
            } catch {
                errorMessage = error.localizedDescription
            }
        }
    }

    /// Changes one profile and sends the result to the hub.
    func save(_ profile: Profile, _ edit: (inout Profile) -> Void) {
        var copy = profile
        edit(&copy)
        send(.saveProfile(copy))
    }

    func loadNights(for side: Side) async {
        do {
            nights[side] = try await client.nights(for: side)
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    // MARK: Eight Sleep import

    var canImport: Bool { client is NetworkHub }

    func importSummary() async throws -> ImportedSummary {
        guard let hub = client as? NetworkHub else { return ImportedSummary() }
        return try await hub.importSummary()
    }

    /// Copies Eight Sleep's nights to the hub, then shows them.
    func importFromEightSleep(
        email: String,
        password: String,
        side: Side,
        progress: @escaping @Sendable (EightSleepImport.Progress) async -> Void
    ) async throws -> EightSleepImport.Progress {
        guard let hub = client as? NetworkHub else { throw HubError.rejected("The demo bed can't import.") }
        let result = try await EightSleepImport.run(email: email, password: password, fallbackSide: side, hub: hub, progress: progress)
        for side in Side.allCases { await loadNights(for: side) }
        return result
    }

    func removeImported(side: Side) async throws {
        guard let hub = client as? NetworkHub else { return }
        try await hub.removeImportedNights(side: side)
        await loadNights(for: side)
    }

    /// Removes this phone from a real hub. The demo bed has nothing to remove.
    func unpair() async {
        try? await (client as? NetworkHub)?.unpair()
    }

    /// Whether the hub starts a profile's sound at bedtime. The real hub
    /// only plays on demand so far; the demo bed does both.
    var playsAudioAtBedtime: Bool { !(client is NetworkHub) }

    /// Whether the hub moves the Base at bedtime and after an alarm. The
    /// real hub only moves it on demand so far.
    var movesBaseBySchedule: Bool { !(client is NetworkHub) }

    /// A one-time pairing for another phone, or nil on the demo bed.
    func newPairing() async throws -> PairingLink? {
        guard let hub = client as? NetworkHub else { return nil }
        return try await hub.newPairingLink()
    }
}
