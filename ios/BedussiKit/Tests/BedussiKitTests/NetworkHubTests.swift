import Foundation
import Testing
@testable import BedussiKit

@Suite struct NetworkHubTests {
    static let fp = String(repeating: "ab", count: 32)
    static let code = String(repeating: "0f", count: 16)

    // A state object as the hub sends it in control mode (docs/API.md).
    static let controlState = """
    {"hub":{"name":"eight-pod","version":"0.1.0","mode":"control"},
     "limits":{"minLevel":-80,"maxLevel":90},
     "left":{"isOn":true,"targetLevel":-20,"currentLevel":-32,"secondsRemaining":43187,
             "targetC":24.6,"waterC":21.87,"power":-0.17,
             "bedC":{"side":25.79,"out":25.28,"center":25.83,"inner":25.65},
             "presence":{"out":991.0,"center":1226.0,"inner":1508.0,"status":"good"}},
     "right":{"isOn":false,"targetLevel":null,"currentLevel":null,"secondsRemaining":null,
              "targetC":null,"waterC":null,"power":null,"bedC":null,"presence":null},
     "water":{"hasWater":false,"isPriming":true,"needsPriming":false,"level":0.81},
     "room":{"ambientC":24.97,"humidityPct":46.28},
     "frank":{"up":true,"connected":true},
     "meta":{"natsConnected":true,"lastMessageMs":1796786728488,"frankHeartbeatMs":null,"changedMs":1796786727984}}
    """

    @Test func readsThePairingLink() throws {
        let link = try #require(PairingLink(string: "bedussi://pair?host=192.168.1.40&port=8790&fp=\(Self.fp.uppercased())&code=\(Self.code)&name=eight%20pod"))
        #expect(link.host == "192.168.1.40")
        #expect(link.port == 8790)
        #expect(link.fingerprint == Self.fp)
        #expect(link.code == Self.code)
        #expect(link.hubName == "eight pod")
    }

    @Test func refusesBadPairingLinks() {
        let good = "host=h&port=8790&fp=\(Self.fp)&code=\(Self.code)"
        #expect(PairingLink(string: "https://pair?\(good)") == nil)
        #expect(PairingLink(string: "bedussi://other?\(good)") == nil)
        #expect(PairingLink(string: "bedussi://pair?host=h&port=0&fp=\(Self.fp)&code=\(Self.code)") == nil)
        #expect(PairingLink(string: "bedussi://pair?host=h&port=8790&fp=abc&code=\(Self.code)") == nil)
        #expect(PairingLink(string: "bedussi://pair?host=h&port=8790&fp=\(Self.fp)&code=zz") == nil)
        #expect(PairingLink(string: "bedussi://pair?port=8790&fp=\(Self.fp)&code=\(Self.code)") == nil)
    }

    @Test func buildsTheBaseURL() {
        let credentials = HubCredentials(host: "192.168.1.40", port: 8790, fingerprint: Self.fp, token: "", deviceID: "d", hubName: "h")
        #expect(credentials.baseURL.absoluteString == "https://192.168.1.40:8790")
        #expect(credentials.baseURL.appending(path: "v1/events").absoluteString == "https://192.168.1.40:8790/v1/events")
    }

    @Test func laysTheStateOverTheSnapshot() throws {
        let state = try JSONDecoder().decode(WireState.self, from: Data(Self.controlState.utf8))
        var snapshot = HubSnapshot.demo
        snapshot.right = SideState(isOn: true, targetLevel: 30, currentLevel: 10)
        let profiles = snapshot.profiles
        state.apply(to: &snapshot)

        #expect(state.isControlling)
        #expect(snapshot.hubName == "eight-pod")
        #expect(snapshot.hubVersion == "0.1.0")
        #expect(snapshot.limits == TemperatureLimits(minLevel: -80, maxLevel: 90))
        #expect(snapshot.left == SideState(isOn: true, targetLevel: -20, currentLevel: -32))
        // Null keeps the last level; a missing isOn means off.
        #expect(snapshot.right == SideState(isOn: false, targetLevel: 30, currentLevel: 10))
        #expect(snapshot.isPriming)
        #expect(!snapshot.hasWater)
        #expect(snapshot.profiles == profiles)
    }

    @Test func toleratesAnEarlyState() throws {
        let json = #"{"hub":{"name":"eight-pod","version":"0.1.0","mode":"shadow"},"limits":{"minLevel":-100,"maxLevel":100},"left":null,"right":null,"water":null,"frank":{"up":null,"connected":null}}"#
        let state = try JSONDecoder().decode(WireState.self, from: Data(json.utf8))
        var snapshot = HubSnapshot.demo
        let before = snapshot
        state.apply(to: &snapshot)
        #expect(!state.isControlling)
        #expect(snapshot.left == before.left)
        #expect(!snapshot.isPriming)
        #expect(snapshot.hasWater == before.hasWater)
    }

    @Test func encodesTheCommandsTheHubRuns() throws {
        func json(_ command: HubCommand) throws -> [String: AnyHashable]? {
            guard let wire = WireCommand(command) else { return nil }
            let data = try JSONEncoder().encode(wire)
            return try JSONSerialization.jsonObject(with: data) as? [String: AnyHashable]
        }
        #expect(try json(.setLevel(.left, level: -20)) == ["type": "setLevel", "zone": "left", "level": -20])
        #expect(try json(.setPower(.both, isOn: true)) == ["type": "setPower", "zone": "both", "isOn": true])
        #expect(try json(.prime) == ["type": "prime"])
        #expect(try json(.setVolume(3)) == nil)
        #expect(try json(.coolFast(.left, minutes: 10)) == nil)
    }

    @Test func parsesTheEventStream() {
        let stream = ": keepalive\n\nevent: state\ndata: {\"a\":1}\n\r\nevent: state\r\ndata:{\"b\":2}\ndata: x\n\ndata: plain\n\n"
        var parser = ServerSentEventParser()
        let events = Array(stream.utf8).compactMap { parser.feed($0) }
        #expect(events == [
            ServerSentEvent(name: "state", data: #"{"a":1}"#),
            ServerSentEvent(name: "state", data: "{\"b\":2}\nx"),
            ServerSentEvent(name: "message", data: "plain"),
        ])
    }

    @Test func hashesTheCertificate() {
        #expect(PinnedTrust.fingerprint(der: Data("abc".utf8)) == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    }

    @Test func mapsHubErrors() {
        #expect(throws: Never.self) { try NetworkHub.check(status: 200, data: Data()) }
        #expect(throws: HubError.unauthorized) { try NetworkHub.check(status: 401, data: Data()) }
        #expect(throws: HubError.rejected("shadow mode")) {
            try NetworkHub.check(status: 409, data: Data(#"{"error":"shadow mode"}"#.utf8))
        }
        #expect(throws: HubError.rejected("The hub answered 502.")) { try NetworkHub.check(status: 502, data: Data()) }
    }

    @Test func refusesCommandsTheHubCannotRun() async {
        let credentials = HubCredentials(host: "127.0.0.1", port: 9, fingerprint: Self.fp, token: "t", deviceID: "d", hubName: "h")
        let hub = NetworkHub(credentials: credentials, base: .demo)
        await #expect(throws: HubError.rejected("The hub can't do this yet.")) {
            try await hub.send(.setVolume(4))
        }
    }

    /// Pairs with a real hub, reads one state, then unpairs.
    /// Run with `BEDUSSI_PAIR_URL='bedussi://pair?...' swift test --filter live`.
    @Test(.enabled(if: ProcessInfo.processInfo.environment["BEDUSSI_PAIR_URL"] != nil))
    func liveHub() async throws {
        let link = try #require(PairingLink(string: ProcessInfo.processInfo.environment["BEDUSSI_PAIR_URL"] ?? ""))
        let credentials = try await NetworkHub.pair(link, deviceName: "BedussiKit test")
        let hub = NetworkHub(credentials: credentials, base: .demo)
        let watcher = Task {
            for await connection in await hub.connections() { print("connection:", connection) }
        }
        defer { watcher.cancel() }
        let first = Task {
            var snapshots = await hub.snapshots().makeAsyncIterator()
            return await snapshots.next()
        }
        let timeout = Task {
            try await Task.sleep(for: .seconds(20))
            first.cancel()
        }
        defer { timeout.cancel() }
        let snapshot = try #require(await first.value, "no state within 20 s")
        print("live:", snapshot.hubName, snapshot.hubVersion, snapshot.left, snapshot.right, snapshot.limits, "priming", snapshot.isPriming)
        #expect(snapshot.hubName == link.hubName || !snapshot.hubName.isEmpty)
        let wrong = HubCredentials(host: link.host, port: link.port, fingerprint: Self.fp, token: credentials.token, deviceID: "x", hubName: "h")
        await #expect(throws: HubError.untrusted) { try await NetworkHub(credentials: wrong, base: .demo).send(.prime) }
        try await hub.unpair()
        await #expect(throws: HubError.unauthorized) { try await hub.send(.setLevel(.left, level: 0)) }
    }
}
