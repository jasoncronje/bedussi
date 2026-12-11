import Foundation

/// No two profiles share a name, compared trimmed and ignoring case. The hub
/// refuses (409) a new profile or a rename to a name another profile has
/// (docs/API.md, saveProfile). Profiles stored twice under one name by an
/// older hub stay, and can be saved while their name doesn't change.
extension Profile {
    /// The name as the hub compares it: trimmed, ignoring case.
    public static func nameKey(_ name: String) -> String {
        name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    }

    /// Whether the two names count as the same.
    public func hasSameName(as other: Profile) -> Bool {
        Profile.nameKey(name) == Profile.nameKey(other.name)
    }
}

extension HubSnapshot {
    /// The other profile `profile` can't be saved next to because it has the
    /// same name, or nil. A profile that keeps the name it is stored under
    /// passes even if another profile shares it (an older hub's duplicate).
    public func profileWithSameName(as profile: Profile) -> Profile? {
        if let stored = self.profile(profile.id), stored.hasSameName(as: profile) { return nil }
        return profiles.first { $0.id != profile.id && $0.hasSameName(as: profile) }
    }

    /// The hub's refusal, worded the same way.
    public static func duplicateNameMessage(_ name: String) -> String {
        "There's already a profile called \(name.trimmingCharacters(in: .whitespacesAndNewlines)). Pick another name."
    }

    /// The profile's name for a sentence. When another profile has the same
    /// name (stored before names had to differ) it adds where it sleeps,
    /// "Alex (both sides)", or failing that whether it's paused, or a number.
    public func sentenceName(_ profile: Profile) -> String {
        let twins = profiles.filter { $0.hasSameName(as: profile) }
        let name = profile.name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard twins.count > 1 else { return name }
        let sameZone = twins.filter { $0.zone == profile.zone }
        if sameZone.count == 1 {
            return "\(name) (\(profile.zone.sidePhrase))"
        }
        if sameZone.filter({ $0.isPaused == profile.isPaused }).count == 1 {
            return "\(name) (\(profile.zone.sidePhrase), \(profile.isPaused ? "paused" : "on"))"
        }
        let number = (twins.firstIndex { $0.id == profile.id } ?? 0) + 1
        return "\(name) (\(number))"
    }
}

extension Zone {
    /// "left side", "both sides": tells two profiles of one name apart.
    public var sidePhrase: String {
        switch self {
        case .left: "left side"
        case .right: "right side"
        case .both: "both sides"
        }
    }
}
