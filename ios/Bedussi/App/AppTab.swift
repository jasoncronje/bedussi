enum AppTab: String, CaseIterable, Identifiable, Hashable {
    case bed = "Bed"
    case sleep = "Sleep"
    case settings = "Settings"

    var id: Self { self }

    var symbol: String {
        switch self {
        case .bed: "bed.double.fill"
        case .sleep: "moon.zzz.fill"
        case .settings: "gearshape.fill"
        }
    }
}
