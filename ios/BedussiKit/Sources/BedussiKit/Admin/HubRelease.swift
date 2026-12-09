import CryptoKit
import Foundation

/// A release's `manifest.json` (docs/RELEASES.md). The hub checks the
/// signature; the app reads what it needs to offer the update and checks
/// the binary it downloads against `size` and `sha256`.
public struct ReleaseManifest: Decodable, Equatable, Sendable {
    public var name: String
    public var version: String
    public var channel: ReleaseChannel
    public var target: String
    public var file: String
    public var size: Int64
    public var sha256: String
    public var published: String?
    public var minAppVersion: String
    public var notes: String?

    public init(name: String = "bedussi-hub", version: String, channel: ReleaseChannel, target: String = "aarch64-unknown-linux-musl",
                file: String, size: Int64, sha256: String, published: String? = nil, minAppVersion: String = "0.1.0", notes: String? = nil) {
        self.name = name
        self.version = version
        self.channel = channel
        self.target = target
        self.file = file
        self.size = size
        self.sha256 = sha256
        self.published = published
        self.minAppVersion = minAppVersion
        self.notes = notes
    }

    public var releaseVersion: ReleaseVersion? { ReleaseVersion(version) }

    public var publishedDate: Date? {
        published.flatMap { try? Date($0, strategy: .iso8601) }
    }

    /// Whether `binary` is the file this manifest names.
    public func matches(_ binary: Data) -> Bool {
        Int64(binary.count) == size && Self.sha256Hex(binary) == sha256.lowercased()
    }

    public static func sha256Hex(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }
}

/// A release found online, ready to offer: its manifest as downloaded, and
/// where its binary is.
public struct AvailableRelease: Equatable, Sendable {
    public var manifest: ReleaseManifest
    /// The manifest's bytes exactly as downloaded, to hand to the hub.
    public var manifestData: Data
    public var binaryURL: URL
    public var pageURL: URL?

    public init(manifest: ReleaseManifest, manifestData: Data, binaryURL: URL, pageURL: URL? = nil) {
        self.manifest = manifest
        self.manifestData = manifestData
        self.binaryURL = binaryURL
        self.pageURL = pageURL
    }

    public init(manifestData: Data, binaryURL: URL, pageURL: URL? = nil) throws {
        manifest = try JSONDecoder().decode(ReleaseManifest.self, from: manifestData)
        self.manifestData = manifestData
        self.binaryURL = binaryURL
        self.pageURL = pageURL
    }
}

/// Where the phone finds and downloads hub releases.
public protocol ReleaseSource: Sendable {
    /// The newest release a hub on `channel` can take: on stable the newest
    /// stable; on nightly the newest nightly or stable. Nil if there is none.
    func newest(for channel: ReleaseChannel) async throws -> AvailableRelease?
    func download(_ release: AvailableRelease) async throws -> Data
}

/// The project's GitHub Releases: public, no token. GitHub allows 60
/// unauthenticated requests an hour per address, so check rarely.
public struct GitHubReleases: ReleaseSource {
    public var repository: String
    private let session: URLSession

    public init(repository: String = "jasoncronje/bedussi", session: URLSession = .shared) {
        self.repository = repository
        self.session = session
    }

    struct Release: Decodable {
        var tagName: String
        var draft: Bool
        var htmlUrl: URL?
        var assets: [Asset]

        struct Asset: Decodable {
            var name: String
            var browserDownloadUrl: URL
        }

        var version: ReleaseVersion? { ReleaseVersion(tagName) }

        func asset(_ name: String) -> URL? {
            assets.first { $0.name == name }?.browserDownloadUrl
        }
    }

    /// Picks the newest release a hub on `channel` takes from GitHub's list:
    /// tags `v<x.y.z>` (stable) and `v<x.y.z>-nightly.<...>`, no drafts,
    /// with a manifest. Local and other pre-release tags are skipped.
    static func pick(_ releases: [Release], for channel: ReleaseChannel) -> Release? {
        releases
            .filter { release in
                guard !release.draft, release.asset("manifest.json") != nil,
                      let version = release.version else { return false }
                if version.prerelease.isEmpty { return true }
                return channel == .nightly && version.isNightly
            }
            .max { $0.version! < $1.version! }
    }

    public func newest(for channel: ReleaseChannel) async throws -> AvailableRelease? {
        var request = URLRequest(url: URL(string: "https://api.github.com/repos/\(repository)/releases?per_page=30")!)
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        let data = try await fetch(request)
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        guard let releases = try? decoder.decode([Release].self, from: data) else {
            throw HubError.unreachable("GitHub sent a list of releases this app doesn't understand.")
        }
        guard let release = Self.pick(releases, for: channel), let manifestURL = release.asset("manifest.json") else { return nil }
        let manifestData = try await fetch(URLRequest(url: manifestURL))
        guard let manifest = try? JSONDecoder().decode(ReleaseManifest.self, from: manifestData) else {
            throw HubError.unreachable("Release \(release.tagName) has a manifest this app doesn't understand.")
        }
        guard let binaryURL = release.asset(manifest.file) else {
            throw HubError.unreachable("Release \(release.tagName) is missing its hub program.")
        }
        return AvailableRelease(manifest: manifest, manifestData: manifestData, binaryURL: binaryURL, pageURL: release.htmlUrl)
    }

    public func download(_ release: AvailableRelease) async throws -> Data {
        try await fetch(URLRequest(url: release.binaryURL))
    }

    private func fetch(_ request: URLRequest) async throws -> Data {
        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await session.data(for: request)
        } catch {
            if Task.isCancelled { throw CancellationError() }
            throw HubError.unreachable("Couldn't reach GitHub: \(error.localizedDescription)")
        }
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        switch status {
        case 200: return data
        case 403, 429: throw HubError.unreachable("GitHub asks to wait before checking again.")
        default: throw HubError.unreachable("GitHub answered \(status).")
        }
    }
}
