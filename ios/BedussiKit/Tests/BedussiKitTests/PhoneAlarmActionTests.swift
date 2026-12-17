import Foundation
import Testing
import BedussiKit

@MainActor
@Suite(.timeLimit(.minutes(1)))
struct PhoneAlarmActionTests {
    @MainActor private final class Inbox {
        var actions: [(PhoneAlarmAction, UUID)] = []
    }

    @Test func responseFinishesOnMainAfterEnqueue() async {
        let id = UUID()
        let cases: [(String, String?, PhoneAlarmAction?)] = [
            ("stop", id.uuidString, .stop),
            ("snooze", id.uuidString, .snooze),
            ("com.apple.UNNotificationDefaultActionIdentifier", id.uuidString, nil),
            ("stop", nil, nil),
            ("snooze", "invalid", nil),
        ]
        for (identifier, alarmID, expected) in cases {
            let inbox = Inbox()
            await withCheckedContinuation { (done: CheckedContinuation<Void, Never>) in
                Task.detached {
                    PhoneAlarmAction.receive(identifier: identifier, alarmID: alarmID) { action, id in
                        inbox.actions.append((action, id))
                    } completion: {
                        MainActor.assumeIsolated {
                            #expect(inbox.actions.count == (expected == nil ? 0 : 1))
                            #expect(inbox.actions.first?.0 == expected)
                            if expected != nil { #expect(inbox.actions.first?.1 == id) }
                        }
                        done.resume()
                    }
                }
            }
        }
    }
}
