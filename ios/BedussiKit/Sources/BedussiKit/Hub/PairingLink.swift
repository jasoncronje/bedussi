import Foundation

/// What the hub's pairing QR code holds:
/// `bedussi://pair?host=<ip>&port=8790&fp=<sha256 hex>&code=<32 hex>&name=<hub name>`.
public struct PairingLink: Equatable, Sendable {
    public var host: String
    public var port: Int
    /// SHA-256 of the hub's certificate (DER), lowercase hex.
    public var fingerprint: String
    /// One-time code, valid for 10 minutes: 32 hex characters from the QR
    /// code, or the 6 digits a person types.
    public var code: String
    public var hubName: String

    public init(host: String, port: Int, fingerprint: String, code: String, hubName: String) {
        self.host = host
        self.port = port
        self.fingerprint = fingerprint.lowercased()
        self.code = code
        self.hubName = hubName
    }

    public init?(string: String) {
        guard let url = URL(string: string) else { return nil }
        self.init(url: url)
    }

    public init?(url: URL) {
        guard url.scheme?.lowercased() == "bedussi", url.host()?.lowercased() == "pair",
              let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems
        else { return nil }
        func value(_ name: String) -> String? {
            items.first { $0.name == name }?.value
        }
        guard let host = value("host"), !host.isEmpty,
              let port = value("port").flatMap(Int.init), (1...65_535).contains(port),
              let fingerprint = value("fp")?.lowercased(), fingerprint.isHex(length: 64),
              let code = value("code")?.lowercased(), code.isHex(length: 32)
        else { return nil }
        self.host = host
        self.port = port
        self.fingerprint = fingerprint
        self.code = code
        self.hubName = value("name") ?? host
    }
}

extension String {
    func isHex(length: Int) -> Bool {
        count == length && allSatisfy(\.isHexDigit)
    }
}
