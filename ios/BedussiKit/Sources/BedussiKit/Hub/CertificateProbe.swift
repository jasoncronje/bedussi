import Foundation
import Synchronization

/// Accepts whatever certificate a hub shows and remembers its fingerprint.
/// Only for the first look at a hub typed in by hand: nothing secret is
/// sent over this session, and the person confirms the fingerprint before
/// the app pins it.
final class CertificateProbe: NSObject, URLSessionTaskDelegate, Sendable {
    private let seen = Mutex<String?>(nil)

    var fingerprint: String? { seen.withLock { $0 } }

    func urlSession(
        _ session: URLSession,
        didReceive challenge: URLAuthenticationChallenge
    ) async -> (URLSession.AuthChallengeDisposition, URLCredential?) {
        evaluate(challenge)
    }

    func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        didReceive challenge: URLAuthenticationChallenge
    ) async -> (URLSession.AuthChallengeDisposition, URLCredential?) {
        evaluate(challenge)
    }

    private func evaluate(_ challenge: URLAuthenticationChallenge) -> (URLSession.AuthChallengeDisposition, URLCredential?) {
        guard challenge.protectionSpace.authenticationMethod == NSURLAuthenticationMethodServerTrust,
              let trust = challenge.protectionSpace.serverTrust
        else { return (.performDefaultHandling, nil) }
        seen.withLock { $0 = PinnedTrust.leafFingerprint(trust) }
        return (.useCredential, URLCredential(trust: trust))
    }
}
