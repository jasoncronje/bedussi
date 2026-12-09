import Foundation

/// Copies a whole Eight Sleep history to the hub, as one profile's nights
/// (`docs/IMPORT.md`).
///
/// Walks back a month at a time from today, sending each month's nights to
/// the hub as it goes, until Eight Sleep has had nothing for a year (or
/// back to 2014). Running it again replaces the nights already there, so
/// it is safe to repeat, and fills in the newest nights.
public enum EightSleepImport {
    public struct Progress: Equatable, Sendable {
        public var monthsRead = 0
        public var nightsSaved = 0
        /// The oldest day saved so far, `YYYY-MM-DD`.
        public var oldestDay: String?
        public var isFinished = false
    }

    /// Where something that sends imported nights to the hub plugs in.
    public typealias Sender = @Sendable ([ImportedNight]) async throws -> Int

    static let windowDays = 31
    static let emptyWindowsToStop = 12
    static let earliest = "2014-01-01"

    public static func run(
        email: String,
        password: String,
        profileID: UUID,
        hub: NetworkHub,
        cloud: EightSleepCloud = EightSleepCloud(),
        timeZone: TimeZone = .current,
        now: Date = .now,
        progress: @Sendable (Progress) async -> Void
    ) async throws -> Progress {
        let account = try await cloud.signIn(email: email, password: password)
        return try await run(
            fetch: { from, to in try await cloud.nights(account, from: from, to: to, timeZone: timeZone) },
            send: { try await hub.importNights($0, profileID: profileID) },
            timeZone: timeZone,
            now: now,
            progress: progress
        )
    }

    /// The walk itself, with the cloud and hub swapped out for tests.
    static func run(
        fetch: @Sendable (_ from: String, _ to: String) async throws -> [ImportedNight],
        send: Sender,
        timeZone: TimeZone,
        now: Date,
        progress: @Sendable (Progress) async -> Void
    ) async throws -> Progress {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = timeZone
        var state = Progress()
        var end = calendar.startOfDay(for: now)
        var emptyInARow = 0
        while emptyInARow < emptyWindowsToStop {
            try Task.checkCancellation()
            let start = calendar.date(byAdding: .day, value: -(windowDays - 1), to: end) ?? end
            let to = day(end, calendar), from = max(day(start, calendar), earliest)
            let nights = try await fetch(from, to)
            for batch in stride(from: 0, to: nights.count, by: 20).map({ Array(nights[$0 ..< min($0 + 20, nights.count)]) }) {
                state.nightsSaved += try await send(batch)
            }
            if let oldest = nights.map(\.day).min() {
                state.oldestDay = min(state.oldestDay ?? oldest, oldest)
            }
            emptyInARow = nights.isEmpty ? emptyInARow + 1 : 0
            state.monthsRead += 1
            await progress(state)
            if from == earliest { break }
            end = calendar.date(byAdding: .day, value: -1, to: start) ?? start
        }
        state.isFinished = true
        await progress(state)
        return state
    }

    static func day(_ date: Date, _ calendar: Calendar) -> String {
        let c = calendar.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }
}
