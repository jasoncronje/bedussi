import Foundation

/// A hub address as a person types it: "10.0.0.5", "pod.local" or
/// "10.0.0.5:8790". The port defaults to the hub's own.
public struct HubAddress: Equatable, Sendable {
    public static let defaultPort = 8790

    public var host: String
    public var port: Int

    public init?(_ text: String) {
        var text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        for prefix in ["https://", "http://"] where text.lowercased().hasPrefix(prefix) {
            text.removeFirst(prefix.count)
        }
        text = String(text.prefix { $0 != "/" })
        var port = Self.defaultPort
        // One colon is host:port; more is a bare IPv6 address.
        let parts = text.split(separator: ":", omittingEmptySubsequences: false)
        if parts.count == 2 {
            guard let typed = Int(parts[1]), (1...65_535).contains(typed) else { return nil }
            text = String(parts[0])
            port = typed
        }
        guard !text.isEmpty, !text.contains(where: \.isWhitespace) else { return nil }
        self.host = text
        self.port = port
    }
}
