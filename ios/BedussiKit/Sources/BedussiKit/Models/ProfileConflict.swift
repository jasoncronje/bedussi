import Foundation

/// A side has at most one active profile. Active means not paused; Away is
/// temporary and does not free the side. The hub refuses a save, resume or
/// side change that breaks this (docs/API.md, Profile conflicts).
extension Profile {
    /// Where both profiles would run, if both were active: `.both` only when
    /// they share both sides. Nil when their sides don't overlap.
    public func sharedZone(with other: Profile) -> Zone? {
        let shared = Set(zone.sides).intersection(other.zone.sides)
        switch (shared.contains(.left), shared.contains(.right)) {
        case (true, true): return .both
        case (true, false): return .left
        case (false, true): return .right
        case (false, false): return nil
        }
    }

    /// Whether the two can't both be active as they are now.
    public func conflicts(with other: Profile) -> Bool {
        other.id != id && !isPaused && !other.isPaused && sharedZone(with: other) != nil
    }
}

/// Two active profiles on one side, as the hub stores them. An older hub
/// could keep such a pair; it runs both until one is paused.
public struct ProfileConflict: Equatable, Sendable {
    public var first: Profile
    public var second: Profile
    public var zone: Zone

    public func other(than profile: Profile) -> Profile? {
        if first.id == profile.id { return second }
        if second.id == profile.id { return first }
        return nil
    }
}

extension HubSnapshot {
    /// The active profiles `profile` would share a side with if it were
    /// active, whatever its own paused state.
    public func blockers(for profile: Profile) -> [Profile] {
        var active = profile
        active.isPaused = false
        return profiles.filter { active.conflicts(with: $0) }
    }

    /// Every pair of active profiles sharing a side. Empty normally.
    public var profileConflicts: [ProfileConflict] {
        var out: [ProfileConflict] = []
        for (index, first) in profiles.enumerated() {
            for second in profiles[(index + 1)...] where first.conflicts(with: second) {
                if let zone = first.sharedZone(with: second) {
                    out.append(ProfileConflict(first: first, second: second, zone: zone))
                }
            }
        }
        return out
    }

    /// The hub's refusal, worded the same way.
    public static func conflictMessage(_ profile: Profile, blockedBy other: Profile) -> String {
        let place = switch profile.sharedZone(with: other) {
        case .left: "the left side"
        case .right: "the right side"
        default: "both sides"
        }
        return "\(other.name) is already on \(place). Pause \(other.name) first, or pick another side for \(profile.name)."
    }
}
