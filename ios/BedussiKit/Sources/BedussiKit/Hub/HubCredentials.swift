import Foundation

/// Everything the app keeps after pairing. Store it in the Keychain: `token`
/// is the only secret, and the hub keeps just its hash.
public struct HubCredentials: Codable, Equatable, Sendable {
    public var host: String
    public var port: Int
    /// SHA-256 of the hub's certificate (DER), lowercase hex. Pinned on every connection.
    public var fingerprint: String
    public var token: String
    public var deviceID: String
    public var hubName: String

    public init(host: String, port: Int, fingerprint: String, token: String, deviceID: String, hubName: String) {
        self.host = host
        self.port = port
        self.fingerprint = fingerprint
        self.token = token
        self.deviceID = deviceID
        self.hubName = hubName
    }

    public var baseURL: URL {
        HubCredentials.baseURL(host: host, port: port)
    }

    static func baseURL(host: String, port: Int) -> URL {
        var components = URLComponents()
        components.scheme = "https"
        components.host = host.contains(":") ? "[\(host)]" : host
        components.port = port
        return components.url ?? URL(fileURLWithPath: "/")
    }
}
