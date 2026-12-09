import Foundation

/// A hub as it answers before pairing: where it is, what it calls itself
/// and which certificate it showed.
public struct HubIdentity: Equatable, Sendable {
    public var host: String
    public var port: Int
    public var name: String
    /// SHA-256 of the certificate the hub showed (DER), lowercase hex.
    public var fingerprint: String

    public init(host: String, port: Int, name: String, fingerprint: String) {
        self.host = host
        self.port = port
        self.name = name
        self.fingerprint = fingerprint
    }

    /// The start of the fingerprint as "A1B2 C3D4", for a person to compare
    /// with what the hub's own pairing command printed.
    public var check: String {
        let head = fingerprint.prefix(8).uppercased()
        return "\(head.prefix(4)) \(head.suffix(4))"
    }

    /// The link to pair with this hub using a typed code.
    public func link(code: String) -> PairingLink {
        PairingLink(host: host, port: port, fingerprint: fingerprint, code: code, hubName: name)
    }
}
