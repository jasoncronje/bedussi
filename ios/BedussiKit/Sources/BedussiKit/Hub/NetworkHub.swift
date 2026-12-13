import Foundation

/// How the connection to the hub stands, for the app to show.
public enum HubConnection: Equatable, Sendable {
    case connecting
    /// Live state is arriving. `isControlling` is false while Eight Sleep's
    /// software still runs the bed (shadow mode): the state is real, but the
    /// hub refuses commands.
    case live(isControlling: Bool)
    /// Lost; retrying on its own.
    case offline(String)
    /// The hub revoked this phone. Pair again. No more retries.
    case unauthorized
    /// The certificate is not the paired one. No more retries.
    case untrusted
}

/// The real hub, over HTTPS on the LAN (`docs/API.md`). Pins the paired
/// certificate, sends the token, and follows `GET /v1/events`, reconnecting
/// on its own.
///
/// The hub serves temperature, water, limits, profiles and the Base's
/// presets, and runs each profile's night itself (Base moves included). Alarms only warm the bed and end the night on the
/// hub so far: they do not vibrate or ring. The Base and speaker come from
/// `base` and stay as they are; commands for them, and for ringing alarms,
/// throw `HubError.rejected`.
///
/// The hub's schedules run in the bed's time zone. When the hub has none,
/// this sets it to the phone's.
public actor NetworkHub: HubClient {
    public nonisolated let credentials: HubCredentials
    let session: URLSession
    let trust: PinnedTrust
    private var snapshot: HubSnapshot
    private var hasState = false
    private var connection: HubConnection = .connecting
    private var snapshotSubscribers: [UUID: AsyncStream<HubSnapshot>.Continuation] = [:]
    private var connectionSubscribers: [UUID: AsyncStream<HubConnection>.Continuation] = [:]
    private var reader: Task<Void, Never>?
    /// Shows a dropped connection as offline once reconnecting takes longer than `reconnectGrace`.
    private var graceTimer: Task<Void, Never>?
    private var sentTimeZone = false
    /// The Base's presets as this phone keeps them, in `presetsURL` when one
    /// is given, for a hub that does not store them. Once the hub sends its
    /// own, those are shown and the phone's are sent up once
    /// (`uploadPhonePresets`).
    private var presets: [BasePreset]
    private let presetsURL: URL?
    /// The phone's saved presets still to send to a hub that stores them.
    /// Nil when there are none, or once they are sent.
    private var phonePresets: [BasePreset]?
    private var isUploadingPresets = false
    /// The hub's presets, nil while it stores none (an older hub).
    private var hubPresets: [BasePreset]?
    private var hasBase = false

    static let eventsIdleTimeout: TimeInterval = 45
    static let maxRetryDelay: Duration = .seconds(15)
    /// How long a dropped live connection may take to come back before it
    /// shows as offline. iOS drops the event stream whenever the app goes to
    /// the background, so coming back always starts with a quick reconnect.
    static let reconnectGrace: Duration = .seconds(3)

    public init(credentials: HubCredentials, base: HubSnapshot, presetsURL: URL? = nil) {
        self.credentials = credentials
        (session, trust) = PinnedTrust.session(fingerprint: credentials.fingerprint)
        self.presetsURL = presetsURL
        let saved = presetsURL.flatMap { try? Data(contentsOf: $0) }.flatMap { try? JSONDecoder().decode([BasePreset].self, from: $0) }
        presets = saved ?? (base.presets.isEmpty ? BasePreset.builtIn : base.presets)
        phonePresets = saved
        var base = base
        base.presets = []
        base.runsBaseSchedule = false
        base.dailyPrime = nil
        base.hubName = credentials.hubName
        snapshot = base
    }

    deinit {
        reader?.cancel()
        session.invalidateAndCancel()
    }

    // MARK: HubClient

    /// Yields once the first live state arrives, then on every change.
    public func snapshots() -> AsyncStream<HubSnapshot> {
        let id = UUID()
        let (stream, continuation) = AsyncStream.makeStream(of: HubSnapshot.self, bufferingPolicy: .bufferingNewest(1))
        snapshotSubscribers[id] = continuation
        continuation.onTermination = { [weak self] _ in
            Task { await self?.unsubscribe(id) }
        }
        if hasState { continuation.yield(snapshot) }
        startReading()
        return stream
    }

    public func send(_ command: HubCommand) async throws {
        // A hub without a preset store: they stay on this phone.
        if hubPresets == nil {
            switch command {
            case .savePreset(let preset):
                if let index = presets.firstIndex(where: { $0.id == preset.id }) {
                    presets[index] = preset
                } else {
                    presets.append(preset)
                }
                return presetsChanged()
            case .deletePreset(let id):
                presets.removeAll { $0.id == id }
                return presetsChanged()
            default:
                break
            }
        }
        guard let wire = WireCommand(command) else {
            throw HubError.rejected("The hub can't do this yet.")
        }
        try await post(wire)
    }

    private func post(_ wire: WireCommand) async throws {
        var request = request("v1/commands", method: "POST")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try HubJSON.encoder.encode(wire)
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        if status == 409, wire.profile != nil {
            // Keep the original refusal if the refresh also fails.
            try? await reloadProfiles()
            let reason = try? JSONDecoder().decode(WireError.self, from: data).error
            throw HubError.rejected(reason ?? "Profiles changed. Reopen the profile and review the latest settings.")
        }
        try Self.check(status: status, data: data)
    }

    private func reloadProfiles() async throws {
        let previous = snapshot.profiles
        let (data, status) = try await Self.perform(request("v1/state"), session: session, trust: trust)
        try Self.check(status: status, data: data)
        // A newer stream update wins over an in-flight read.
        guard snapshot.profiles == previous else { return }
        let state = try HubJSON.decoder.decode(WireState.self, from: data)
        guard let profiles = state.profiles?.compactMap(\.value), !profiles.isEmpty, profiles != previous else { return }
        snapshot.profiles = profiles
        for subscriber in snapshotSubscribers.values { subscriber.yield(snapshot) }
    }

    /// Sends the presets this phone kept before the hub stored them, once:
    /// each one the hub lacks or holds differently, and deletes the built-ins
    /// the phone had deleted. Presets another phone added stay. The file goes
    /// once all are sent; a failure tries again on the next state.
    private func uploadPhonePresets() async {
        guard let saved = phonePresets, let onHub = hubPresets, !isUploadingPresets else { return }
        isUploadingPresets = true
        defer { isUploadingPresets = false }
        let changed = saved.filter { preset in onHub.first { $0.id == preset.id } != preset }
        let deleted = BasePreset.builtIn.filter { builtIn in
            !saved.contains { $0.id == builtIn.id } && onHub.contains { $0.id == builtIn.id }
        }
        do {
            for preset in changed { try await post(WireCommand(type: "savePreset", preset: preset)) }
            for preset in deleted { try await post(WireCommand(type: "deletePreset", id: preset.id.uuidString)) }
        } catch {
            return
        }
        phonePresets = nil
        if let presetsURL { try? FileManager.default.removeItem(at: presetsURL) }
    }

    /// Keeps the presets on this phone and shows them at once.
    private func presetsChanged() {
        if let presetsURL, let data = try? JSONEncoder().encode(presets) {
            try? data.write(to: presetsURL, options: .atomic)
        }
        phonePresets = presets
        guard hasState else { return }
        snapshot.presets = Self.shownPresets(presets, hasBase: hasBase, limits: snapshot.baseLimits)
        for subscriber in snapshotSubscribers.values { subscriber.yield(snapshot) }
    }

    /// The presets to show: none without a Base (which hides Elevation),
    /// else each one held inside what the Base can reach.
    static func shownPresets(_ presets: [BasePreset], hasBase: Bool, limits: BaseLimits) -> [BasePreset] {
        guard hasBase else { return [] }
        return presets.map { preset in
            var preset = preset
            preset.head = min(max(preset.head, 0), limits.maxHead)
            preset.feet = min(max(preset.feet, 0), limits.maxFeet)
            return preset
        }
    }

    /// Sets the time zone the hub's schedules run in, as an IANA name.
    public func setTimeZone(_ identifier: String) async throws {
        var request = request("v1/commands", method: "POST")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try HubJSON.encoder.encode(WireCommand(type: "setTimeZone", timeZone: identifier))
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        try Self.check(status: status, data: data)
    }

    /// The hub's own nights and naps on this side, from its sleep sessions
    /// (`docs/API.md`: Sessions and metrics). Nights imported from Eight
    /// Sleep belong to a profile: `importedNights(profileID:)`.
    public func nights(for side: Side) async throws -> [NightSummary] {
        try await hubNights(for: side)
    }

    // MARK: Presence labels

    public func presenceLabels(limit: Int = 100) async throws -> [PresenceLabel] {
        var request = request("v1/presence/labels")
        request.url?.append(queryItems: [URLQueryItem(name: "limit", value: String(limit))])
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        if status == 404 { throw HubError.notFound("presence labels; update the hub first") }
        try Self.check(status: status, data: data)
        guard let reply = try? HubJSON.decoder.decode(WireLabels.self, from: data) else {
            throw HubError.unreachable("The hub sent a reply this app doesn't understand.")
        }
        return reply.labels
    }

    public func addPresenceLabel(side: Side, state: PresenceLabel.State) async throws -> PresenceLabel {
        var request = request("v1/presence/labels", method: "POST")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(["side": side.rawValue, "state": state.rawValue])
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        if status == 404 { throw HubError.notFound("presence labels; update the hub first") }
        try Self.check(status: status, data: data)
        guard let reply = try? HubJSON.decoder.decode(WireLabel.self, from: data) else {
            throw HubError.unreachable("The hub sent a reply this app doesn't understand.")
        }
        return reply.label
    }

    public func removePresenceLabel(id: Int64) async throws {
        let request = request("v1/presence/labels/\(id)", method: "DELETE")
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        // Already gone counts as removed.
        if status == 404, (try? JSONDecoder().decode(WireError.self, from: data))?.error == "no such label" { return }
        try Self.check(status: status, data: data)
    }

    // MARK: Custom tones

    public func addTone(_ audio: Data, name: String, progress: @escaping @Sendable (Double) -> Void) async throws -> Soundscape {
        var request = request("v1/sounds", method: "POST")
        request.url?.append(queryItems: [URLQueryItem(name: "name", value: name)])
        request.setValue("application/octet-stream", forHTTPHeaderField: "Content-Type")
        // The hub converts the file before it answers.
        request.timeoutInterval = 120
        let data: Data
        let status: Int
        do {
            let (body, response) = try await session.upload(for: request, from: audio, delegate: UploadProgress(progress))
            (data, status) = (body, (response as? HTTPURLResponse)?.statusCode ?? 0)
        } catch {
            if trust.sawMismatch { throw HubError.untrusted }
            if Task.isCancelled { throw CancellationError() }
            throw HubError.unreachable(error.localizedDescription)
        }
        if status == 404 || status == 405 { throw HubError.notFound("custom tones; update the hub first") }
        if status == 413 { throw HubError.rejected("That file is too large: a tone can be at most 25 MB.") }
        try Self.check(status: status, data: data)
        guard let reply = try? JSONDecoder().decode(WireSound.self, from: data) else {
            throw HubError.unreachable("The hub sent a reply this app doesn't understand.")
        }
        return reply.sound
    }

    public func renameTone(id: String, name: String) async throws {
        var request = request("v1/sounds/\(id)", method: "PATCH")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(["name": name])
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        try Self.check(status: status, data: data)
    }

    public func removeTone(id: String) async throws {
        let request = request("v1/sounds/\(id)", method: "DELETE")
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        // Already gone counts as removed.
        if status == 404 { return }
        try Self.check(status: status, data: data)
    }

    // MARK: Eight Sleep import

    /// Stores one profile's nights on the hub, replacing any of the same
    /// day. Returns how many it saved.
    public func importNights(_ nights: [ImportedNight], profileID: UUID) async throws -> Int {
        var saved = 0
        for start in stride(from: 0, to: nights.count, by: 20) {
            var request = request("v1/imports/eight-sleep", method: "POST")
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            let batch = Array(nights[start ..< min(start + 20, nights.count)])
            request.httpBody = try HubJSON.encoder.encode(WireImport(profileId: profileID.uuidString.lowercased(), nights: batch))
            let (data, status) = try await Self.perform(request, session: session, trust: trust)
            try Self.check(status: status, data: data)
            saved += (try? JSONDecoder().decode(WireSaved.self, from: data))?.saved ?? 0
        }
        return saved
    }

    /// How many imported nights the hub holds per profile.
    public func importSummary() async throws -> ImportedSummary {
        let (data, status) = try await Self.perform(request("v1/imports/eight-sleep"), session: session, trust: trust)
        try Self.check(status: status, data: data)
        guard let summary = try? JSONDecoder().decode(ImportedSummary.self, from: data) else {
            throw HubError.unreachable("The hub sent a reply this app doesn't understand.")
        }
        return summary
    }

    /// A profile's latest imported nights, most recent first. None from a
    /// hub too old to hold them.
    public func importedNights(profileID: UUID, limit: Int = 30) async throws -> [ImportedNight] {
        var request = request("v1/imports/eight-sleep/\(profileID.uuidString.lowercased())")
        request.url?.append(queryItems: [URLQueryItem(name: "limit", value: String(limit))])
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        if status == 404 { return [] }
        try Self.check(status: status, data: data)
        guard let reply = try? HubJSON.decoder.decode(WireNights.self, from: data) else {
            throw HubError.unreachable("The hub sent a reply this app doesn't understand.")
        }
        return reply.nights
    }

    /// Removes every imported night of a profile. Returns how many.
    @discardableResult
    public func removeImportedNights(profileID: UUID) async throws -> Int {
        let request = request("v1/imports/eight-sleep/\(profileID.uuidString.lowercased())", method: "DELETE")
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        try Self.check(status: status, data: data)
        return (try? JSONDecoder().decode(WireRemoved.self, from: data))?.removed ?? 0
    }

    /// The latest snapshot, live or not.
    public var currentSnapshot: HubSnapshot { snapshot }

    // MARK: Connection

    public func connections() -> AsyncStream<HubConnection> {
        let id = UUID()
        let (stream, continuation) = AsyncStream.makeStream(of: HubConnection.self, bufferingPolicy: .bufferingNewest(1))
        connectionSubscribers[id] = continuation
        continuation.onTermination = { [weak self] _ in
            Task { await self?.unsubscribe(id) }
        }
        continuation.yield(connection)
        startReading()
        return stream
    }

    /// Stops following the hub. Subscribing again starts over.
    public func stop() {
        reader?.cancel()
        reader = nil
        graceTimer?.cancel()
        graceTimer = nil
    }

    // MARK: Devices

    /// Removes this phone from the hub. Its token stops working at once.
    public func unpair() async throws {
        let request = request("v1/devices/\(credentials.deviceID)", method: "DELETE")
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        try Self.check(status: status, data: data)
        stop()
    }

    /// A one-time link for pairing another phone, to show as a QR code.
    public func newPairingLink() async throws -> PairingLink {
        let request = request("v1/pairing-codes", method: "POST")
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        try Self.check(status: status, data: data)
        guard let reply = try? JSONDecoder().decode(WirePairingCode.self, from: data),
              var link = PairingLink(string: reply.url)
        else { throw HubError.unreachable("The hub sent a reply this app doesn't understand.") }
        link.shortCode = reply.shortCode
        return link
    }

    /// Asks the hub at an address typed by hand who it is, and notes the
    /// certificate it shows. Nothing is trusted yet: the person compares
    /// `HubIdentity.check` with the hub's own before pairing.
    public static func identify(_ address: HubAddress) async throws -> HubIdentity {
        let probe = CertificateProbe()
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 8
        configuration.waitsForConnectivity = false
        configuration.urlCache = nil
        configuration.httpCookieStorage = nil
        let session = URLSession(configuration: configuration, delegate: probe, delegateQueue: nil)
        defer { session.finishTasksAndInvalidate() }
        let url = HubCredentials.baseURL(host: address.host, port: address.port).appending(path: "v1/health")
        let data: Data
        do {
            let (body, response) = try await session.data(from: url)
            guard (response as? HTTPURLResponse)?.statusCode == 200 else {
                throw HubError.unreachable("That address didn't answer like a Bedussi hub.")
            }
            data = body
        } catch let error as HubError {
            throw error
        } catch {
            if Task.isCancelled { throw CancellationError() }
            throw HubError.unreachable("No hub answered at that address.")
        }
        guard let health = try? JSONDecoder().decode(WireHealth.self, from: data), health.ok,
              let fingerprint = probe.fingerprint
        else { throw HubError.unreachable("That address didn't answer like a Bedussi hub.") }
        return HubIdentity(host: address.host, port: address.port, name: health.name ?? address.host, fingerprint: fingerprint)
    }

    /// Pairs this phone using the link from the hub's QR code.
    public static func pair(_ link: PairingLink, deviceName: String) async throws -> HubCredentials {
        let (session, trust) = PinnedTrust.session(fingerprint: link.fingerprint)
        defer { session.finishTasksAndInvalidate() }
        let name = String(deviceName.filter { !$0.isNewline }.prefix(64))
        var request = URLRequest(url: HubCredentials.baseURL(host: link.host, port: link.port).appending(path: "v1/pair"))
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(WirePairBody(code: link.code, deviceName: name.isEmpty ? "iPhone" : name))
        let (data, status) = try await perform(request, session: session, trust: trust)
        if status == 403 {
            throw HubError.rejected("This pairing code is wrong, used or expired. Make a new one on the hub.")
        }
        try check(status: status, data: data)
        guard let reply = try? JSONDecoder().decode(WirePairReply.self, from: data),
              reply.token.isHex(length: 64)
        else { throw HubError.unreachable("The hub sent a reply this app doesn't understand.") }
        return HubCredentials(
            host: link.host, port: link.port, fingerprint: link.fingerprint,
            token: reply.token, deviceID: reply.deviceId, hubName: link.hubName
        )
    }

    // MARK: Reading events

    private enum ReadOutcome {
        case stop
        case retry(hadState: Bool)
    }

    private func startReading() {
        guard reader == nil else { return }
        reader = Task { [weak self] in
            var delay: Duration = .seconds(1)
            while !Task.isCancelled {
                guard let outcome = await self?.readEvents() else { return }
                switch outcome {
                case .stop:
                    return
                case .retry(let hadState):
                    // A stream that was delivering state reconnects at once.
                    if hadState {
                        delay = .seconds(1)
                        continue
                    }
                    try? await Task.sleep(for: delay)
                    delay = min(delay * 2, NetworkHub.maxRetryDelay)
                }
            }
        }
    }

    private func readEvents() async -> ReadOutcome {
        if case .live = connection { setConnection(.connecting) }
        var request = request("v1/events")
        request.timeoutInterval = Self.eventsIdleTimeout
        request.setValue("text/event-stream", forHTTPHeaderField: "Accept")
        var hadState = false
        do {
            let (bytes, response) = try await session.bytes(for: request)
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            if status == 401 {
                setConnection(.unauthorized)
                return .stop
            }
            guard status == 200 else {
                setConnection(.offline("The hub answered \(status)."))
                return .retry(hadState: false)
            }
            var parser = ServerSentEventParser()
            for try await byte in bytes {
                guard let event = parser.feed(byte), event.name == "state",
                      let state = try? HubJSON.decoder.decode(WireState.self, from: Data(event.data.utf8))
                else { continue }
                receive(state)
                hadState = true
            }
            lost("The hub closed the connection.", hadState: hadState)
        } catch {
            if trust.sawMismatch {
                setConnection(.untrusted)
                return .stop
            }
            if Task.isCancelled { return .stop }
            lost(error.localizedDescription, hadState: hadState)
        }
        return .retry(hadState: hadState)
    }

    /// A stream that was delivering state shows as reconnecting for
    /// `reconnectGrace` first; anything else is offline at once.
    private func lost(_ reason: String, hadState: Bool) {
        guard hadState else {
            setConnection(.offline(reason))
            return
        }
        setConnection(.connecting)
        graceTimer?.cancel()
        graceTimer = Task { [weak self] in
            try? await Task.sleep(for: NetworkHub.reconnectGrace)
            guard !Task.isCancelled else { return }
            await self?.graceEnded(reason)
        }
    }

    private func graceEnded(_ reason: String) {
        if connection == .connecting { setConnection(.offline(reason)) }
    }

    func receive(_ state: WireState) {
        if state.timeZone == nil, !sentTimeZone {
            sentTimeZone = true
            let identifier = TimeZone.current.identifier
            Task { try? await self.setTimeZone(identifier) }
        }
        var next = snapshot
        state.apply(to: &next)
        hasBase = state.base?.isThere == true || state.accessories?.baseMs != nil
        hubPresets = state.presets.map { $0.compactMap(\.value) }
        next.presets = Self.shownPresets(hubPresets ?? presets, hasBase: hasBase, limits: next.baseLimits)
        next.runsBaseSchedule = hubPresets != nil
        if hubPresets != nil, phonePresets != nil {
            Task { await self.uploadPhonePresets() }
        }
        setConnection(.live(isControlling: state.isControlling))
        guard !hasState || next != snapshot else { return }
        snapshot = next
        hasState = true
        for subscriber in snapshotSubscribers.values { subscriber.yield(next) }
    }

    private func setConnection(_ value: HubConnection) {
        guard value != connection else { return }
        connection = value
        for subscriber in connectionSubscribers.values { subscriber.yield(value) }
    }

    private func unsubscribe(_ id: UUID) {
        snapshotSubscribers[id] = nil
        connectionSubscribers[id] = nil
        if snapshotSubscribers.isEmpty, connectionSubscribers.isEmpty { stop() }
    }

    // MARK: HTTP

    func request(_ path: String, method: String = "GET") -> URLRequest {
        var request = URLRequest(url: credentials.baseURL.appending(path: path))
        request.httpMethod = method
        request.setValue("Bearer \(credentials.token)", forHTTPHeaderField: "Authorization")
        return request
    }

    static func perform(_ request: URLRequest, session: URLSession, trust: PinnedTrust) async throws -> (Data, Int) {
        do {
            let (data, response) = try await session.data(for: request)
            return (data, (response as? HTTPURLResponse)?.statusCode ?? 0)
        } catch {
            if trust.sawMismatch { throw HubError.untrusted }
            if Task.isCancelled { throw CancellationError() }
            throw HubError.unreachable(error.localizedDescription)
        }
    }

    static func check(status: Int, data: Data) throws {
        switch status {
        case 200:
            return
        case 401:
            throw HubError.unauthorized
        default:
            let text = (try? JSONDecoder().decode(WireError.self, from: data))?.error
            throw HubError.rejected(text ?? "The hub answered \(status).")
        }
    }
}

/// Tells an upload's caller how much of the body has been sent.
private final class UploadProgress: NSObject, URLSessionTaskDelegate, Sendable {
    let report: @Sendable (Double) -> Void

    init(_ report: @escaping @Sendable (Double) -> Void) {
        self.report = report
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didSendBodyData bytesSent: Int64, totalBytesSent: Int64, totalBytesExpectedToSend: Int64) {
        guard totalBytesExpectedToSend > 0 else { return }
        report(Double(totalBytesSent) / Double(totalBytesExpectedToSend))
    }
}

private struct WireSound: Decodable {
    var sound: Soundscape
}

private struct WireImport: Encodable {
    var profileId: String
    var nights: [ImportedNight]
}

private struct WireLabels: Decodable {
    var labels: [PresenceLabel]
}

private struct WireLabel: Decodable {
    var label: PresenceLabel
}

private struct WireNights: Decodable {
    var nights: [ImportedNight]
}

private struct WireSaved: Decodable {
    var saved: Int
}

private struct WireRemoved: Decodable {
    var removed: Int
}

/// `GET /v1/health`, the one route that needs no pairing.
private struct WireHealth: Decodable {
    var ok: Bool
    var name: String?
}
