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
