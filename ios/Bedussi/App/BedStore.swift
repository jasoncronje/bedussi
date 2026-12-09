import BedussiKit
import Foundation
import Observation

/// The hub's latest state, and the one place commands leave the app from.
@Observable
final class BedStore {
    private(set) var snapshot: HubSnapshot?
    private(set) var nights: [Side: [NightSummary]] = [:]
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

    /// Follows the hub until the surrounding task is cancelled.
    func run() async {
        try? FileManager.default.createDirectory(at: .applicationSupportDirectory, withIntermediateDirectories: true)
        for await snapshot in await client.snapshots() {
            self.snapshot = snapshot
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
}
