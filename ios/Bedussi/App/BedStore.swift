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

    /// Removes this phone from a real hub. The demo bed has nothing to remove.
    func unpair() async {
        try? await (client as? NetworkHub)?.unpair()
    }

    /// A one-time pairing link for another phone, or nil on the demo bed.
    func newPairingURL() async throws -> String? {
        guard let hub = client as? NetworkHub else { return nil }
        let link = try await hub.newPairingLink()
        var components = URLComponents()
        components.scheme = "bedussi"
        components.host = "pair"
        components.queryItems = [
            URLQueryItem(name: "host", value: link.host),
            URLQueryItem(name: "port", value: String(link.port)),
            URLQueryItem(name: "fp", value: link.fingerprint),
            URLQueryItem(name: "code", value: link.code),
            URLQueryItem(name: "name", value: link.hubName),
        ]
        return components.string
    }
}
