import Foundation
import Testing
@testable import BedussiKit

struct RingingTapsTests {
    @Test func aHubWithoutRingingTapsGetsTheDefaults() throws {
        let json = #"{"double": {"type": "cooler", "steps": 1}, "triple": null, "quad": null}"#
        let taps = try JSONDecoder().decode(SideTaps.self, from: Data(json.utf8))
        #expect(taps.ringing == RingingTaps())
        #expect(taps.ringing.double == .snoozeAlarm(minutes: 9))
        #expect(taps.ringing.triple == .stopAlarm)
    }

    @Test func ringingTapsRoundTripAndKeepOnlyAlarmActions() throws {
        var taps = SideTaps()
        taps.ringing[.double] = .stopAlarm
        taps.ringing[.triple] = nil
        taps.ringing[.quad] = .warmer(steps: 1)
        let back = try JSONDecoder().decode(SideTaps.self, from: JSONEncoder().encode(taps.checked))
        #expect(back.ringing == RingingTaps(double: .stopAlarm, triple: nil, quad: nil))
    }
}
