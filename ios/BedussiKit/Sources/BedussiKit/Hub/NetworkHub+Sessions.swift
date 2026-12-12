import Foundation

/// Sleep sessions on the real hub (`docs/API.md`: Sessions and metrics,
/// Session settings, Hand edits, Rebuilds and hindsight). None of it changes
/// the bed, so the hub takes it in shadow mode too.
extension NetworkHub {
    public func sessions(for who: SleepSession.Who? = nil, includingDeleted: Bool = false, limit: Int = 100) async throws -> [SleepSession] {
        var request = request("v1/sessions")
        var query = [URLQueryItem(name: "limit", value: String(limit))]
        if let who { query.append(URLQueryItem(name: "side", value: who.rawValue)) }
        if includingDeleted { query.append(URLQueryItem(name: "deleted", value: "true")) }
        request.url?.append(queryItems: query)
        return try await sessionReply(request, as: WireSessions.self).sessions
    }

    public func editSession(id: Int64, _ edit: SessionEdit) async throws -> SleepSession {
        var request = request("v1/sessions/\(id)", method: "PATCH")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(edit)
        return try await sessionReply(request, as: WireSession.self).session
    }

    public func deleteSession(id: Int64) async throws -> SleepSession {
        try await sessionReply(request("v1/sessions/\(id)", method: "DELETE"), as: WireSession.self).session
    }

    public func sessionSettings() async throws -> SessionSettingsState {
        try await sessionReply(request("v1/sessions/settings"), as: SessionSettingsState.self)
    }

    public func setSessionSettings(_ change: SessionSettingsChange) async throws -> SessionSettingsState {
        var request = request("v1/sessions/settings", method: "PUT")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(change)
        return try await sessionReply(request, as: SessionSettingsState.self)
    }

    public func rebuildSessions() async throws -> SessionSettingsState {
        try await sessionReply(request("v1/sessions/rebuild", method: "POST"), as: SessionSettingsState.self)
    }

    /// The side's nights and naps as summaries: the session's averages, and
    /// for the newest `charted` its 10 s points as samples for the charts.
    /// A session for the whole bed counts for both sides. A hub without the
    /// session routes has none.
    func hubNights(for side: Side, charted: Int = 10) async throws -> [NightSummary] {
        let all: [SleepSession]
        do {
            all = try await sessions(limit: 200)
        } catch HubError.notFound {
            return []
        }
        let mine = all
            .filter { !$0.deleted && ($0.who == SleepSession.Who(side) || $0.who == .bed) }
            .sorted { $0.bedOut > $1.bedOut }
        let points = await withTaskGroup(of: (Int64, [VitalSample]).self) { group in
            for session in mine.prefix(charted) {
                group.addTask { (session.id, (try? await self.samples(session: session.id, side: side)) ?? []) }
            }
            var found: [Int64: [VitalSample]] = [:]
            for await (id, samples) in group { found[id] = samples }
            return found
        }
        return mine.map { session in
            var night = NightSummary(id: "hub-\(session.id)", side: side, bedIn: session.bedIn, bedOut: session.bedOut, samples: points[session.id] ?? [])
            night.reportedHeartRate = session.summary?.hr?.avg
            night.reportedBreathingRate = session.summary?.br?.avg
            night.reportedHRV = session.summary?.hrv?.avg
            night.kind = session.kind
            night.sessionID = session.id
            return night
        }
    }

    /// One session's 10 s points on `side` as samples. A window without a
    /// heart rate is left out; a missing breathing rate, HRV or bed
    /// temperature takes the last one seen, so a sample is always whole.
    private func samples(session id: Int64, side: Side) async throws -> [VitalSample] {
        let reply = try await sessionReply(request("v1/sessions/\(id)"), as: WirePoints.self)
        let sideName = side == .left ? "left" : "right"
        var last = (br: Double?.none, hrv: Double?.none, bed: Double?.none)
        var samples: [VitalSample] = []
        for point in reply.points where point.side == nil || point.side == sideName {
            last.br = point.br ?? last.br
            last.hrv = point.hrv ?? last.hrv
            last.bed = point.bedTemp ?? last.bed
            guard let hr = point.hr, let br = last.br, let hrv = last.hrv, let bed = last.bed else { continue }
            samples.append(VitalSample(time: Date(timeIntervalSince1970: point.startMs / 1000), heartRate: hr, breathingRate: br, hrv: hrv, bedTemperature: bed, movement: point.movement))
        }
        return samples
    }

    private func sessionReply<Reply: Decodable>(_ request: URLRequest, as type: Reply.Type) async throws -> Reply {
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        return try Self.sessionReply(status: status, data: data, as: type)
    }

    /// Reads a reply from the session routes. A hub from before them answers
    /// 404 ("no such session", since `settings` is no id) or 405 to the
    /// settings and edit routes; an id the hub doesn't know is 404 too.
    /// A started rebuild is 202.
    static func sessionReply<Reply: Decodable>(status: Int, data: Data, as type: Reply.Type) throws -> Reply {
        switch status {
        case 404, 405:
            throw HubError.notFound("that; it may need a newer hub")
        case 200, 202:
            guard let reply = try? HubJSON.decoder.decode(type, from: data) else {
                throw HubError.unreachable("The hub sent a reply this app doesn't understand.")
            }
            return reply
        default:
            try check(status: status, data: data)
            throw HubError.unreachable("The hub answered \(status).")
        }
    }
}

private struct WireSessions: Decodable {
    var sessions: [SleepSession]
}

private struct WireSession: Decodable {
    var session: SleepSession
}

private struct WirePoints: Decodable {
    struct Point: Decodable {
        var side: String?
        var startMs: Double
        var hr: Double?
        var br: Double?
        var hrv: Double?
        var movement: Double?
        var bedTemp: Double?
    }

    var points: [Point]
}
