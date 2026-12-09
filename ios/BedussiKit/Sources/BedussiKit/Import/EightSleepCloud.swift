import Foundation

public enum EightSleepError: Error, Equatable, Sendable, LocalizedError {
    /// Eight Sleep refused the email or password.
    case signInRefused
    case unreachable(String)
    /// Eight Sleep answered with something this app doesn't understand: its
    /// private API may have changed.
    case unexpected(String)
    /// This login may not read that sleeper's nights.
    case notShared

    public var errorDescription: String? {
        switch self {
        case .signInRefused: "Eight Sleep didn't accept that email and password."
        case .unreachable(let reason): "Couldn't reach Eight Sleep. \(reason)"
        case .unexpected(let what): "Eight Sleep answered in a way this app doesn't understand (\(what))."
        case .notShared: "Eight Sleep doesn't let this login read that sleeper's nights. They can import with their own login."
        }
    }
}

/// Eight Sleep's private app API: sign in and read nightly trends. Read only.
/// It can change without notice (`docs/IMPORT.md`).
public struct EightSleepCloud: Sendable {
    public struct Account: Sendable {
        let token: String
        /// The signed-in sleeper.
        public let userID: String
    }

    /// Someone whose nights this login can read: the signed-in person, and
    /// whoever Eight Sleep has on the other side of the same bed.
    public struct Sleeper: Equatable, Sendable, Identifiable {
        public var id: String
        /// First name, as set in the Eight Sleep app.
        public var name: String?
        /// The side Eight Sleep has them on now.
        public var side: Side?
        public var isYou: Bool
    }

    static let authURL = URL(string: "https://auth-api.8slp.net/v1/tokens")!
    static let apiURL = URL(string: "https://client-api.8slp.net/v1")!
    // The Eight Sleep app's own client, as published in the open-source
    // Home Assistant integration (pyEight).
    static let clientID = "0894c7f33bb94800a03f1f4df13a4f38"
    static let clientSecret = "f0954a3ed5763ba3d06834c73731a32f15f168f47d4f164751275def86db0c76"

    /// How long after leaving the bed a night counts as over, even while
    /// Eight Sleep still calls the day `incomplete` (it can for most of the day).
    static let settleSeconds: TimeInterval = 3600

    private let session: URLSession

    public init(session: URLSession = .shared) {
        self.session = session
    }

    /// Signs in. The password is sent once and not kept.
    public func signIn(email: String, password: String) async throws -> Account {
        var request = URLRequest(url: Self.authURL)
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONSerialization.data(withJSONObject: [
            "client_id": Self.clientID,
            "client_secret": Self.clientSecret,
            "grant_type": "password",
            "username": email.trimmingCharacters(in: .whitespacesAndNewlines),
            "password": password,
        ])
        let (data, status) = try await perform(request)
        if status == 400 || status == 401 || status == 403 { throw EightSleepError.signInRefused }
        guard status == 200,
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let token = object["access_token"] as? String,
              let userID = object["userId"] as? String
        else { throw EightSleepError.unexpected("sign-in \(status)") }
        return Account(token: token, userID: userID)
    }

    /// The sleepers on the signed-in person's bed: them first, then the
    /// other side's, if Eight Sleep has one there.
    public func sleepers(_ account: Account) async throws -> [Sleeper] {
        let me = try await object(account, "users/me")["user"] as? [String: Any] ?? [:]
        var sides: [String: Any] = [:]
        if let deviceID = Self.deviceID(me) {
            sides = try await object(account, "devices/\(deviceID)", query: [.init(name: "filter", value: "leftUserId,rightUserId")])["result"] as? [String: Any] ?? [:]
        }
        var out = Self.sleepers(userID: account.userID, me: me, sides: sides)
        for i in out.indices where !out[i].isYou {
            // A partner whose profile this login can't read still gets a row.
            let user = (try? await object(account, "users/\(out[i].id)"))?["user"] as? [String: Any]
            out[i].name = user?["firstName"] as? String
        }
        return out
    }

    static func deviceID(_ me: [String: Any]) -> String? {
        (me["currentDevice"] as? [String: Any])?["id"] as? String ?? (me["devices"] as? [String])?.first
    }

    /// The signed-in person first, then the other side's sleeper, if any.
    static func sleepers(userID: String, me: [String: Any], sides: [String: Any]) -> [Sleeper] {
        let current = ((me["currentDevice"] as? [String: Any])?["side"] as? String).flatMap(Side.init(rawValue:))
        var out = [Sleeper(id: userID, name: me["firstName"] as? String, side: current, isYou: true)]
        for side in Side.allCases {
            guard let id = sides["\(side.rawValue)UserId"] as? String, !id.isEmpty else { continue }
            if id == userID {
                out[0].side = side
            } else if !out.contains(where: { $0.id == id }) {
                out.append(Sleeper(id: id, name: nil, side: side, isYou: false))
            }
        }
        return out
    }

    /// One sleeper's nights from `from` to `to` (inclusive, `YYYY-MM-DD`
    /// days in `timeZone`). Nights still being processed are left out.
    public func nights(_ account: Account, of userID: String, from: String, to: String, timeZone: TimeZone) async throws -> [ImportedNight] {
        var components = URLComponents(url: Self.apiURL.appending(path: "users/\(userID)/trends"), resolvingAgainstBaseURL: false)!
        components.queryItems = [
            .init(name: "tz", value: timeZone.identifier),
            .init(name: "from", value: from),
            .init(name: "to", value: to),
            .init(name: "include-main", value: "false"),
            .init(name: "include-all-sessions", value: "true"),
            .init(name: "model-version", value: "v2"),
        ]
        var request = URLRequest(url: components.url!)
        request.setValue("Bearer \(account.token)", forHTTPHeaderField: "Authorization")
        var attempt = 0
        while true {
            let (data, status) = try await perform(request)
            if status == 429, attempt < 3 {
                attempt += 1
                try await Task.sleep(for: .seconds(5 * attempt))
                continue
            }
            if status == 401 { throw EightSleepError.signInRefused }
            if status == 403 { throw EightSleepError.notShared }
            guard status == 200,
                  let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let days = object["days"] as? [[String: Any]]
            else { throw EightSleepError.unexpected("trends \(status)") }
            let endedBefore = Date.now.addingTimeInterval(-Self.settleSeconds)
            return days.compactMap { ImportedNight(eightSleepDay: $0, endedBefore: endedBefore) }
        }
    }

    private func object(_ account: Account, _ path: String, query: [URLQueryItem] = []) async throws -> [String: Any] {
        var url = Self.apiURL.appending(path: path)
        if !query.isEmpty { url.append(queryItems: query) }
        var request = URLRequest(url: url)
        request.setValue("Bearer \(account.token)", forHTTPHeaderField: "Authorization")
        let (data, status) = try await perform(request)
        if status == 401 { throw EightSleepError.signInRefused }
        guard status == 200, let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw EightSleepError.unexpected("\(path.split(separator: "/").first ?? "") \(status)")
        }
        return object
    }

    private func perform(_ request: URLRequest) async throws -> (Data, Int) {
        var request = request
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        request.timeoutInterval = 60
        do {
            let (data, response) = try await session.data(for: request)
            return (data, (response as? HTTPURLResponse)?.statusCode ?? 0)
        } catch {
            if Task.isCancelled { throw CancellationError() }
            throw EightSleepError.unreachable(error.localizedDescription)
        }
    }
}

extension ImportedNight {
    /// Reads one day of Eight Sleep's trends (`days[]`). Nil when the day
    /// has no finished session. Eight Sleep keeps last night `incomplete`
    /// for hours while its app already shows it; such a night is read once
    /// it ended before `endedBefore`, without the score (still 0 then).
    /// Importing again later replaces it.
    init?(eightSleepDay d: [String: Any], endedBefore: Date = .distantPast) {
        let incomplete = d["incomplete"] as? Bool == true
        guard let day = d["day"] as? String else { return nil }
        let sessions = d["sessions"] as? [[String: Any]] ?? []
        let main = sessions.first { ($0["id"] as? String) == (d["mainSessionId"] as? String) } ?? sessions.first
        guard let start = isoDate(d["presenceStart"]), let end = isoDate(d["presenceEnd"]), end >= start,
              !incomplete || end <= endedBefore
        else { return nil }
        let device = main?["device"] as? [String: Any]
        let side = (device?["side"] as? String).flatMap(Side.init(rawValue:))
        self.init(day: day, side: side, presenceStart: start, presenceEnd: end)

        let quality = d["sleepQualityScore"] as? [String: Any]
        func current(_ key: String) -> Double? { number((quality?[key] as? [String: Any])?["current"]) }
        let stageSummary = main?["stageSummary"] as? [String: Any]

        sessionId = main?["id"] as? String
        sleepStart = isoDate(d["sleepStart"])
        sleepEnd = isoDate(d["sleepEnd"])
        timeZone = main?["timezone"] as? String
        presenceSeconds = number(d["presenceDuration"])
        sleepSeconds = number(d["sleepDuration"])
        deepSeconds = number(d["deepDuration"])
        remSeconds = number(d["remDuration"])
        lightSeconds = number(d["lightDuration"])
        awakeSeconds = number(stageSummary?["awakeDuration"])
        wasoSeconds = number(d["wasoDuration"])
        score = incomplete ? nil : number(d["score"])
        heartRate = current("heartRate")
        hrv = current("hrv")
        breathingRate = current("respiratoryRate")
        tossAndTurns = number(d["tnt"])
        snoreSeconds = number(d["snoreDuration"])
        stages = (main?["stages"] as? [[String: Any]] ?? []).compactMap { s in
            guard let stage = s["stage"] as? String, let seconds = number(s["duration"]) else { return nil }
            return Stage(stage: stage, seconds: seconds)
        }

        let ts = main?["timeseries"] as? [String: Any] ?? [:]
        func points(_ key: String) -> [Point] {
            (ts[key] as? [[Any]] ?? []).compactMap { pair in
                guard pair.count == 2, let time = isoDate(pair[0]), let value = number(pair[1]) else { return nil }
                return Point(time: time, value: value)
            }
        }
        series.heartRate = points("heartRate")
        // `rmssd` is the series behind the HRV the Eight Sleep app shows. Its
        // `hrv` series is another measure, with readings in the hundreds.
        series.hrv = points("rmssd")
        let hourly = points("nemeanRespiratoryRate")
        series.breathingRate = hourly.isEmpty ? points("respiratoryRate") : hourly
        series.bedTempC = points("tempBedC")
        series.roomTempC = points("tempRoomC")
    }
}

private func number(_ value: Any?) -> Double? {
    guard let n = value as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID() else { return nil }
    let d = n.doubleValue
    return d.isFinite ? d : nil
}

private func isoDate(_ value: Any?) -> Date? {
    guard let s = value as? String else { return nil }
    return (try? Date.ISO8601FormatStyle(includingFractionalSeconds: true).parse(s))
        ?? (try? Date.ISO8601FormatStyle().parse(s))
}
