import Foundation

/// Priming once a day at a set time, for the whole bed. The hub runs it in
/// the bed's time zone and skips a day when someone is using the bed.
public struct DailyPrime: Codable, Equatable, Sendable {
    public enum Outcome: String, Codable, Sendable {
        case ran, skipped, failed
    }

    /// How the last day's prime went.
    public struct Result: Codable, Equatable, Sendable {
        public var at: Date
        public var outcome: Outcome
        /// Why it was skipped or failed, ready to show: "the left side is on".
        public var reason: String?

        public init(at: Date, outcome: Outcome, reason: String? = nil) {
            self.at = at
            self.outcome = outcome
            self.reason = reason
        }
    }

    public var enabled: Bool
    public var time: TimeOfDay
    /// Nil until the first day it was due.
    public var last: Result?

    /// Off, at 14:00: the hub's default.
    public init(enabled: Bool = false, time: TimeOfDay = TimeOfDay(hour: 14), last: Result? = nil) {
        self.enabled = enabled
        self.time = time
        self.last = last
    }
}
