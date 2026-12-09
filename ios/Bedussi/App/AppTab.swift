enum AppTab: String, CaseIterable, Identifiable {
    case bed = "Bed"
    case sleep = "Sleep"

    var id: Self { self }
}
