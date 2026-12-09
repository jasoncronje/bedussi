import Foundation

public enum HubError: Error, Equatable, Sendable, LocalizedError {
    case notFound(String)
    case rejected(String)

    public var errorDescription: String? {
        switch self {
        case .notFound(let what): "The hub could not find \(what)."
        case .rejected(let reason): reason
        }
    }
}
