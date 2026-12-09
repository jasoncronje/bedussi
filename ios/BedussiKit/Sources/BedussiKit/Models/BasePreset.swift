import Foundation

public struct BasePreset: Codable, Equatable, Sendable, Identifiable {
    public var id: UUID
    public var name: String
    public var head: Double
    public var feet: Double
    /// An SF Symbol for the preset. Nil takes one from the name.
    public var symbol: String?

    public init(id: UUID = UUID(), name: String, head: Double, feet: Double, symbol: String? = nil) {
        self.id = id
        self.name = name
        self.head = head
        self.feet = feet
        self.symbol = symbol
    }

    /// The symbol to show: its own, or what the name suggests.
    public var icon: String {
        symbol ?? Self.builtIn.first { $0.name.lowercased() == name.lowercased() }?.symbol ?? "bookmark.fill"
    }

    /// The positions every bed starts with. The app keeps them for a hub
    /// that stores none; their ids never change, so a profile can name one.
    public static let builtIn: [BasePreset] = [
        BasePreset(id: fixed(1), name: "Flat", head: 0, feet: 0, symbol: "bed.double.fill"),
        BasePreset(id: fixed(2), name: "Sleep", head: 8, feet: 4, symbol: "moon.fill"),
        BasePreset(id: fixed(3), name: "Relax", head: 25, feet: 20, symbol: "sofa.fill"),
        BasePreset(id: fixed(4), name: "Read", head: 45, feet: 10, symbol: "book.fill"),
    ]

    private static func fixed(_ number: Int) -> UUID {
        UUID(uuidString: "BED00000-0000-4000-8000-00000000000\(number)") ?? UUID()
    }
}
