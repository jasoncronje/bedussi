import Foundation

/// Optional hardware a bed may have. The hub remembers each one it has heard
/// from, so a Base or speaker that drops out shows as offline instead of
/// vanishing, and a bed without them never shows their controls.
public struct Accessories: Codable, Equatable, Sendable {
    public var base: Accessory
    public var speaker: Accessory

    public init(base: Accessory = Accessory(), speaker: Accessory = Accessory()) {
        self.base = base
        self.speaker = speaker
    }
}

public struct Accessory: Codable, Equatable, Sendable {
    public enum Status: String, Codable, Sendable {
        /// The hub has never heard from it: this bed doesn't have one.
        case notDetected
        case connected
        /// Seen before, not connected now.
        case offline
    }

    public var status: Status
    /// When the hub first heard from it.
    public var firstSeen: Date?

    public init(status: Status = .notDetected, firstSeen: Date? = nil) {
        self.status = status
        self.firstSeen = firstSeen
    }

    /// This bed has one, connected or not.
    public var isPresent: Bool { status != .notDetected }
    public var isOffline: Bool { status == .offline }

    /// From what the hub reports: `connected` true, false or not yet checked
    /// (nil), and when it was first seen (nil: never).
    static func from(connected: Bool?, seenMs: Double?) -> Accessory {
        let firstSeen = seenMs.map { Date(timeIntervalSince1970: $0 / 1000) }
        if connected == true { return Accessory(status: .connected, firstSeen: firstSeen) }
        return Accessory(status: firstSeen == nil ? .notDetected : .offline, firstSeen: firstSeen)
    }
}
