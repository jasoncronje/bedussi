import CryptoKit
import Foundation
import Security
import Synchronization

/// Accepts the hub only if SHA-256 of its leaf certificate equals the pinned
/// fingerprint. The hub's certificate is self-signed, so hostname and CA
/// checks are skipped by design: the pin replaces them.
final class PinnedTrust: NSObject, URLSessionTaskDelegate, Sendable {
    let fingerprint: String
    private let mismatch = Mutex(false)

    init(fingerprint: String) {
        self.fingerprint = fingerprint.lowercased()
    }

    /// Whether a connection was refused because the certificate did not match.
    var sawMismatch: Bool { mismatch.withLock { $0 } }

    func urlSession(
        _ session: URLSession,
        didReceive challenge: URLAuthenticationChallenge
    ) async -> (URLSession.AuthChallengeDisposition, URLCredential?) {
        evaluate(challenge)
    }

    // `bytes(for:)` asks the task-level method, not the session-level one.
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
        guard Self.leafFingerprint(trust) == fingerprint else {
            mismatch.withLock { $0 = true }
            return (.cancelAuthenticationChallenge, nil)
        }
        return (.useCredential, URLCredential(trust: trust))
    }

    static func leafFingerprint(_ trust: SecTrust) -> String? {
        guard let chain = SecTrustCopyCertificateChain(trust) as? [SecCertificate],
              let leaf = chain.first
        else { return nil }
        return fingerprint(der: SecCertificateCopyData(leaf) as Data)
    }

    static func fingerprint(der: Data) -> String {
        SHA256.hash(data: der).map { String(format: "%02x", $0) }.joined()
    }

    /// A session that trusts only the pinned hub. Invalidate it when done:
    /// the session keeps its delegate alive.
    static func session(fingerprint: String, requestTimeout: TimeInterval = 15) -> (URLSession, PinnedTrust) {
        let trust = PinnedTrust(fingerprint: fingerprint)
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = requestTimeout
        configuration.waitsForConnectivity = false
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        configuration.urlCache = nil
        configuration.httpCookieStorage = nil
        return (URLSession(configuration: configuration, delegate: trust, delegateQueue: nil), trust)
    }
}
