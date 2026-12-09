import Foundation
import Testing
@testable import BedussiKit

@Suite struct ManualPairingTests {
    @Test func readsTypedAddresses() throws {
        #expect(HubAddress("10.0.0.5") == HubAddress(" 10.0.0.5:8790 "))
        let custom = try #require(HubAddress("https://pod.local:9000/v1/health"))
        #expect(custom.host == "pod.local")
        #expect(custom.port == 9000)
        #expect(HubAddress("fe80::1")?.host == "fe80::1")
    }

    @Test func refusesBadAddresses() {
        #expect(HubAddress("") == nil)
        #expect(HubAddress("10.0.0.5:0") == nil)
        #expect(HubAddress("10.0.0.5:port") == nil)
        #expect(HubAddress("my pod") == nil)
    }

    @Test func checkIsTheStartOfTheFingerprint() {
        let identity = HubIdentity(host: "10.0.0.5", port: 8790, name: "pod", fingerprint: "a1b2c3d4" + String(repeating: "0", count: 56))
        #expect(identity.check == "A1B2 C3D4")
        let link = identity.link(code: "123456")
        #expect(link.code == "123456")
        #expect(link.fingerprint == identity.fingerprint)
        #expect(link.hubName == "pod")
    }
}

@Suite struct BuiltInPresetTests {
    @Test func presetsShowOnlyWithABaseAndInsideItsLimits() throws {
        let limits = BaseLimits(maxHead: 30, maxFeet: 20)
        let shown = NetworkHub.shownPresets(BasePreset.builtIn, hasBase: true, limits: limits)
        #expect(shown.map(\.name) == ["Flat", "Sleep", "Relax", "Read"])
        #expect(shown.map(\.id) == BasePreset.builtIn.map(\.id))
        #expect(shown[3].head == 30)
        #expect(NetworkHub.shownPresets(BasePreset.builtIn, hasBase: false, limits: limits).isEmpty)

        func base(_ json: String) throws -> WireState.Base {
            try JSONDecoder().decode(WireState.Base.self, from: Data(json.utf8))
        }
        #expect(try base(#"{"connected":true,"head":0,"feet":0}"#).isThere)
        #expect(try base(#"{"connected":null,"head":3,"feet":0}"#).isThere)
        #expect(try !base(#"{"connected":false,"head":0,"feet":0}"#).isThere)
        #expect(try !base(#"{"connected":null,"head":null,"feet":null}"#).isThere)
    }

    @Test func savedPresetsStayOnThePhone() async throws {
        let url = URL.temporaryDirectory.appending(path: "presets-\(UUID().uuidString).json")
        defer { try? FileManager.default.removeItem(at: url) }
        let credentials = HubCredentials(host: "127.0.0.1", port: 9, fingerprint: String(repeating: "a", count: 64), token: "t", deviceID: "d", hubName: "h")
        var read = BasePreset.builtIn[3]
        read.head = 33
        try await NetworkHub(credentials: credentials, base: HubSnapshot(hubName: "h", hubVersion: ""), presetsURL: url).send(.savePreset(read))
        let saved = try JSONDecoder().decode([BasePreset].self, from: Data(contentsOf: url))
        #expect(saved.count == 4)
        #expect(saved[3].head == 33)
    }

    @Test func presetsHaveSymbols() {
        #expect(BasePreset(name: "read", head: 1, feet: 1).icon == "book.fill")
        #expect(BasePreset(name: "TV", head: 1, feet: 1).icon == "bookmark.fill")
        #expect(BasePreset(name: "TV", head: 1, feet: 1, symbol: "tv.fill").icon == "tv.fill")
    }
}
