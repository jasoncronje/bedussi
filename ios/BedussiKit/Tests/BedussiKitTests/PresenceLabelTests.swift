import Foundation
import Testing
@testable import BedussiKit

@Suite struct PresenceLabelTests {
    @Test func readsTheHubsLabel() throws {
        // As `POST /v1/presence/labels` answers (docs/API.md).
        let json = #"{"id":7,"side":"right","state":"out","atMs":1796853600123,"device":"d1"}"#
        let label = try HubJSON.decoder.decode(PresenceLabel.self, from: Data(json.utf8))
        #expect(label.id == 7)
        #expect(label.side == .right)
        #expect(label.state == .out)
        #expect(label.at == Date(timeIntervalSince1970: 1_796_853_600.123))
        #expect(label.device == "d1")
    }

    @Test func latestPerSide() {
        let at = Date(timeIntervalSince1970: 1_000)
        let labels = [
            PresenceLabel(id: 1, side: .left, state: .in, at: at, device: ""),
            PresenceLabel(id: 3, side: .left, state: .out, at: at, device: ""),
            PresenceLabel(id: 2, side: .right, state: .in, at: at.addingTimeInterval(60), device: ""),
        ]
        #expect(labels.latest(on: .left)?.id == 3, "same time: the later id wins")
        #expect(labels.latest(on: .right)?.id == 2)
        #expect([PresenceLabel]().latest(on: .left) == nil)
    }

    @Test func theDemoBedKeepsLabels() async throws {
        let hub = SimulatedHub()
        let a = await hub.addPresenceLabel(side: .left, state: .in)
        let b = await hub.addPresenceLabel(side: .right, state: .in)
        #expect(await hub.presenceLabels(limit: 10).map(\.id) == [b.id, a.id])
        #expect(await hub.presenceLabels(limit: 1).map(\.id) == [b.id])
        await hub.removePresenceLabel(id: b.id)
        #expect(await hub.presenceLabels(limit: 10).map(\.id) == [a.id])
    }
}
