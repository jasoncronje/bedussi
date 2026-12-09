enum AppTab: String, CaseIterable, Identifiable, Hashable {
    case bed = "Bed"
    case sleep = "Sleep"

    var id: Self { self }

    var symbol: String {
        switch self {
        case .bed: "bed.double.fill"
        case .sleep: "moon.zzz.fill"
        }
    }
}
