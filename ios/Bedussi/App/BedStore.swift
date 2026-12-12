import BedussiKit
import Foundation
import Observation

/// The hub's latest state, and the one place commands leave the app from.
@Observable
final class BedStore {
    private(set) var snapshot: HubSnapshot?
    /// Per profile, most recent first: the hub's nights for the profile's
    /// side, plus the profile's nights imported from Eight Sleep.
    private(set) var nights: [UUID: [NightSummary]] = [:]
    private(set) var failedNightLoads: Set<UUID> = []
    /// Presence labels, most recent first (`loadLabels`).
    private(set) var labels: [PresenceLabel] = []
    /// False when the hub is too old to keep labels; the label keys hide.
    private(set) var hasLabels = true
    /// How the link to a real hub stands. Nil for the demo bed.
    private(set) var connection: HubConnection?
    var errorMessage: String?

    private let client: any HubClient

    init(client: any HubClient) {
        self.client = client
    }

    /// The demo bed in the app, not a hub.
    var isDemo: Bool { !(client is NetworkHub) }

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

    /// Sends `command` and throws, for a screen that shows its own error
    /// (a sheet covers the app's error alert).
    func sendNow(_ command: HubCommand) async throws {
        try await client.send(command)
    }

    /// Why bed commands can't go out now, or nil when they can.
    var controlProblem: String? {
        if isOffline { return "The hub isn't answering." }
        if isReadOnly { return "Eight Sleep runs the bed, so the hub can't ring it." }
        return nil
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

    /// Pauses `others`, then saves `profile`, waiting for the hub at each
    /// step: the hub refuses two active profiles on a side, so the order
    /// matters. Returns the hub's refusal, or nil once all of it is saved.
    func claim(_ profile: Profile, pausing others: [Profile]) async -> String? {
        do {
            for var other in others where !other.isPaused {
                other.isPaused = true
                try await client.send(.saveProfile(other))
            }
            try await client.send(.saveProfile(profile))
            return nil
        } catch {
            return error.localizedDescription
        }
    }

    /// Changes one profile and sends the result to the hub.
    func save(_ profile: Profile, _ edit: (inout Profile) -> Void) {
        var copy = profile
        edit(&copy)
        send(.saveProfile(copy))
    }

    func loadNights(for profile: Profile) async {
        let side = profile.zone.profileSide
        failedNightLoads.remove(profile.id)
        do {
            var list = try await client.nights(for: side)
            if let hub = client as? NetworkHub {
                list += try await hub.importedNights(profileID: profile.id).map { NightSummary(imported: $0, side: side) }
            }
            guard !Task.isCancelled else { return }
            // The hub's own night wins over an imported one ending the same day.
            let day = { Calendar.current.dateComponents([.year, .month, .day], from: $0) }
            let measured = Set(list.filter { !$0.isImported && !$0.isNap }.map { day($0.bedOut) })
            nights[profile.id] = list.sorted { $0.bedOut > $1.bedOut }.filter {
                !$0.isImported || !measured.contains(day($0.bedOut))
            }
        } catch {
            guard !Task.isCancelled else { return }
            if nights[profile.id] == nil {
                failedNightLoads.insert(profile.id)
            } else {
                errorMessage = error.localizedDescription
            }
        }
    }

    // MARK: Custom tones

    /// Adds an audio file as an alarm tone. The hub converts it first.
    func addTone(_ audio: Data, name: String, progress: @escaping @Sendable (Double) -> Void) async throws -> Soundscape {
        try await client.addTone(audio, name: name, progress: progress)
    }

    func renameTone(id: String, name: String) async throws {
        try await client.renameTone(id: id, name: name)
    }

    func removeTone(id: String) async throws {
        try await client.removeTone(id: id)
    }

    // MARK: Presence labels

    func loadLabels() async {
        do {
            labels = try await client.presenceLabels(limit: 200)
            hasLabels = true
        } catch HubError.notFound {
            hasLabels = false
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    /// Records "in bed" or "out of bed" on a side now. Changes nothing on the bed.
    func addLabel(_ side: Side, _ state: PresenceLabel.State) async -> PresenceLabel? {
        do {
            let label = try await client.addPresenceLabel(side: side, state: state)
            labels.insert(label, at: 0)
            return label
        } catch {
            errorMessage = error.localizedDescription
            return nil
        }
    }

    func removeLabel(_ label: PresenceLabel) async {
        do {
            try await client.removePresenceLabel(id: label.id)
            labels.removeAll { $0.id == label.id }
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    // MARK: Sleep sessions

    /// Everyone's nights and naps, newest first, deleted ones included (`loadSessions`).
    private(set) var sessions: [SleepSession] = []
    /// The session rules, the bed mode and the rebuild. Nil until the hub
    /// has answered, and on a hub too old for them: their rows hide.
    private(set) var sessionState: SessionSettingsState?

    /// Whether the hub takes hand edits, session settings and rebuilds.
    var hasSessions: Bool { sessionState != nil }

    /// Asks the hub for the session settings. Quiet when it can't: this runs
    /// as screens appear, and offline the last answer stays.
    func loadSessionSettings() async {
        do {
            let wasRunning = sessionState?.rebuild.running ?? false
            let state = try await client.sessionSettings()
            sessionState = state
            if wasRunning, !state.rebuild.running { await sessionsChanged() }
        } catch HubError.notFound {
            sessionState = nil
        } catch {}
    }

    func loadSessions() async {
        do {
            sessions = try await client.sessions(for: nil, includingDeleted: true, limit: 400)
        } catch HubError.notFound {
            sessions = []
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    /// A hand edit of one session; a delete when the edit says so. Returns
    /// the session as the hub now has it, or nil when it refused.
    @discardableResult
    func editSession(_ session: SleepSession, _ edit: SessionEdit) async -> SleepSession? {
        do {
            let updated = edit.deleted == true
                ? try await client.deleteSession(id: session.id)
                : try await client.editSession(id: session.id, edit)
            if let index = sessions.firstIndex(where: { $0.id == updated.id }) {
                sessions[index] = updated
            }
            await reloadNights()
            return updated
        } catch {
            errorMessage = error.localizedDescription
            return nil
        }
    }

    /// Changes session settings. With "rebuild history" on, a changed rule
    /// starts a rebuild, which `sessionState` then shows as running.
    func changeSessionSettings(_ change: SessionSettingsChange) async {
        do {
            sessionState = try await client.setSessionSettings(change)
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func rebuildSessions() async {
        do {
            sessionState = try await client.rebuildSessions()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    /// A rebuild ended: what it changed shows in the lists and on Sleep.
    private func sessionsChanged() async {
        await loadSessions()
        await reloadNights()
    }

    /// The Sleep screen's nights again, for every profile it has shown.
    private func reloadNights() async {
        for id in nights.keys {
            if let profile = snapshot?.profile(id) { await loadNights(for: profile) }
        }
    }

    // MARK: Eight Sleep import

    var canImport: Bool { client is NetworkHub }

    func importSummary() async throws -> ImportedSummary {
        guard let hub = client as? NetworkHub else { return ImportedSummary() }
        return try await hub.importSummary()
    }

    /// Signs in to Eight Sleep and lists the sleepers on that login's bed.
    func eightSleepSleepers(email: String, password: String) async throws -> (EightSleepCloud.Account, [EightSleepCloud.Sleeper]) {
        let cloud = EightSleepCloud()
        let account = try await cloud.signIn(email: email, password: password)
        return (account, try await cloud.sleepers(account))
    }

    /// Copies each mapped sleeper's nights to the hub, then shows them.
    func importFromEightSleep(
        _ mappings: [EightSleepImport.Mapping],
        account: EightSleepCloud.Account,
        progress: @escaping @Sendable (EightSleepImport.Progress) async -> Void
    ) async throws -> EightSleepImport.Progress {
        guard let hub = client as? NetworkHub else { throw HubError.rejected("The demo bed can't import.") }
        let result = try await EightSleepImport.run(mappings, account: account, hub: hub, progress: progress)
        for profile in snapshot?.profiles ?? [] where mappings.contains(where: { $0.profileID == profile.id }) {
            await loadNights(for: profile)
        }
        return result
    }

    func removeImported(_ profile: Profile) async throws {
        guard let hub = client as? NetworkHub else { return }
        try await hub.removeImportedNights(profileID: profile.id)
        await loadNights(for: profile)
    }

    /// Removes this phone from a real hub. The demo bed has nothing to remove.
    func unpair() async {
        try? await (client as? NetworkHub)?.unpair()
    }

    /// Whether the hub starts a profile's sound at bedtime. The real hub
    /// only plays on demand so far; the demo bed does both.
    var playsAudioAtBedtime: Bool { !(client is NetworkHub) }

    /// Whether the hub moves the Base at bedtime and after an alarm: the demo
    /// bed, and a real hub that stores the presets (it runs both).
    var movesBaseBySchedule: Bool { snapshot?.runsBaseSchedule ?? true }

    /// A one-time pairing for another phone, or nil on the demo bed.
    func newPairing() async throws -> PairingLink? {
        guard let hub = client as? NetworkHub else { return nil }
        return try await hub.newPairingLink()
    }
}
