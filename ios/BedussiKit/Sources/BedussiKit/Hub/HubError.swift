import Foundation

public enum HubError: Error, Equatable, Sendable, LocalizedError {
    case notFound(String)
    case rejected(String)
    /// The hub no longer accepts this phone's token. Pair again.
    case unauthorized
    /// The server's certificate is not the one this phone paired with.
    case untrusted
    /// The hub did not answer, or answered something that is not the API.
    case unreachable(String)

    public var errorDescription: String? {
        switch self {
        case .notFound(let what): "The hub could not find \(what)."
        case .rejected(let reason): reason
        case .unauthorized: "This phone is no longer paired with the hub."
        case .untrusted: "The hub's certificate is not the one this phone paired with."
        case .unreachable(let reason): reason
        }
    }
}
