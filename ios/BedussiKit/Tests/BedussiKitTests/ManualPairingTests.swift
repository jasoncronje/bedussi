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
