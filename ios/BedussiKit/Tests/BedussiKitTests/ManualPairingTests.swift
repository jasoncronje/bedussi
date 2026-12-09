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
    private func applied(_ json: String, to snapshot: HubSnapshot = HubSnapshot(hubName: "h", hubVersion: "")) throws -> HubSnapshot {
        var snapshot = snapshot
        try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &snapshot)
        return snapshot
    }

    @Test func aConnectedBaseGetsTheBuiltInPresets() throws {
        let there = try applied(#"{"base":{"connected":true,"head":0,"feet":0,"maxHead":30,"maxFeet":20}}"#)
        #expect(there.presets.map(\.name) == ["Flat", "Sleep", "Relax", "Read"])
        #expect(there.presets.map(\.id) == BasePreset.builtIn.map(\.id))
        #expect(there.presets[3].head == 30)
        #expect(there.currentPreset?.name == "Flat")

        let away = try applied(#"{"base":{"connected":false,"head":0,"feet":0}}"#, to: there)
        #expect(away.presets.isEmpty)
        #expect(try applied(#"{"base":{"connected":null,"head":null,"feet":null}}"#).presets.isEmpty)
    }

    @Test func presetsHaveSymbols() {
        #expect(BasePreset(name: "read", head: 1, feet: 1).icon == "book.fill")
        #expect(BasePreset(name: "TV", head: 1, feet: 1).icon == "bookmark.fill")
        #expect(BasePreset(name: "TV", head: 1, feet: 1, symbol: "tv.fill").icon == "tv.fill")
    }
}
