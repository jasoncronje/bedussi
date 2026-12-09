import Foundation

/// A semantic version as the hub's releases use them (`docs/RELEASES.md`):
/// `0.2.0`, `0.3.0-nightly.20261210`, `0.2.0-dev.gabc1234`. Ordered the
/// semver way, never as strings: `0.2.0 < 0.3.0-nightly.1 < 0.3.0`.
public struct ReleaseVersion: Comparable, Hashable, Sendable, CustomStringConvertible {
    public var major: Int
    public var minor: Int
    public var patch: Int
    /// The parts after `-`, split on `.`. Empty for a release.
    public var prerelease: [String]

    /// Reads `1.2.3`, `v1.2.3`, `1.2.3-pre.1` and `1.2.3+build`; nil for anything else.
    public init?(_ text: String) {
        var text = Substring(text.trimmingCharacters(in: .whitespaces))
        if text.hasPrefix("v") { text = text.dropFirst() }
        if let plus = text.firstIndex(of: "+") { text = text[..<plus] }
        let core: Substring
        if let dash = text.firstIndex(of: "-") {
            core = text[..<dash]
            prerelease = text[text.index(after: dash)...].split(separator: ".", omittingEmptySubsequences: false).map(String.init)
            if prerelease.contains(where: \.isEmpty) { return nil }
        } else {
            core = text
            prerelease = []
        }
        let numbers = core.split(separator: ".", omittingEmptySubsequences: false)
        guard numbers.count == 3,
              numbers.allSatisfy({ !$0.isEmpty && $0.allSatisfy(\.isASCII) && $0.allSatisfy(\.isNumber) }),
              let major = Int(numbers[0]), let minor = Int(numbers[1]), let patch = Int(numbers[2])
        else { return nil }
        (self.major, self.minor, self.patch) = (major, minor, patch)
    }

    public var description: String {
        "\(major).\(minor).\(patch)" + (prerelease.isEmpty ? "" : "-" + prerelease.joined(separator: "."))
    }

    /// A nightly (`-nightly.`), as opposed to a stable release or a local build.
    public var isNightly: Bool { prerelease.first == "nightly" }

    /// A local build (`tools/hub/install.sh --dev`): `-dev.g<commit>`.
    public var isDev: Bool { prerelease.first == "dev" }

    /// `1.2.3`, without any pre-release.
    public var core: String { "\(major).\(minor).\(patch)" }

    /// The pre-release part, if any: `nightly.20261210`, `dev.gabc1234`.
    public var suffix: String? { prerelease.isEmpty ? nil : prerelease.joined(separator: ".") }

    public static func < (a: ReleaseVersion, b: ReleaseVersion) -> Bool {
        if (a.major, a.minor, a.patch) != (b.major, b.minor, b.patch) {
            return (a.major, a.minor, a.patch) < (b.major, b.minor, b.patch)
        }
        // A pre-release sorts before its release.
        switch (a.prerelease.isEmpty, b.prerelease.isEmpty) {
        case (true, true): return false
        case (true, false): return false
        case (false, true): return true
        case (false, false): break
        }
        for (x, y) in zip(a.prerelease, b.prerelease) where x != y {
            switch (Int(x), Int(y)) {
            case let (i?, j?): return i < j
            case (.some, nil): return true
            case (nil, .some): return false
            case (nil, nil): return x < y
            }
        }
        return a.prerelease.count < b.prerelease.count
    }
}
