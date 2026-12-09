import BedussiKit

extension HubSnapshot {
    /// `side` if its profile is in use in the current mode, otherwise the first that is.
    func resolved(_ side: Side) -> Side {
        profileSides.contains(side) ? side : profileSides.first ?? .left
    }

    func title(of zone: Zone) -> String {
        zone == .both ? String(localized: "Whole bed") : self[profile: zone.profileSide].name
    }
}
