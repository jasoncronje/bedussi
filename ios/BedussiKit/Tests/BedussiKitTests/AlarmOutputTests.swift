import Testing
import BedussiKit

@Suite struct AlarmOutputTests {
    private let profile = Profile(name: "Alex", zone: .left)
    private let silent = Alarm(vibrates: false, thermalWakeMinutes: 0)

    @Test func bedOutputs() {
        var snapshot = HubSnapshot(hubName: "Bed", hubVersion: "1")
        func warns(_ alarm: Alarm) -> Bool {
            alarm.bedOutputWarning(in: snapshot, for: profile, isDemo: false) != nil
        }
        #expect(warns(silent))
        #expect(!warns(Alarm(thermalWakeMinutes: 0)))
        #expect(!warns(Alarm(vibrates: false)))
        var alarm = silent
        alarm.isEnabled = false
        #expect(!warns(alarm))
        alarm.isEnabled = true
        alarm.soundID = "rise"
        #expect(!warns(alarm))
        alarm.soundVolume = 0
        #expect(warns(alarm))
        snapshot.speaker.volume = 0
        alarm.soundVolume = nil
        #expect(warns(alarm))
        alarm.soundVolume = 40
        #expect(!warns(alarm))
        snapshot.accessories = Accessories(speaker: Accessory(status: .offline))
        #expect(warns(alarm))
    }

    @Test func phoneOnly() {
        var snapshot = HubSnapshot(hubName: "Bed", hubVersion: "1")
        var sleeper = profile
        func mentionsPhone(demo: Bool = false) -> Bool {
            silent.bedOutputWarning(in: snapshot, for: sleeper, isDemo: demo)?.contains("phone") == true
        }
        #expect(!mentionsPhone())
        snapshot.isControlling = true
        #expect(mentionsPhone())
        #expect(!mentionsPhone(demo: true))
        sleeper.isPaused = true
        #expect(!mentionsPhone())
        sleeper.isPaused = false
        sleeper.isAway = true
        #expect(!mentionsPhone())
        sleeper.isAway = false
        snapshot.isControlling = false
        #expect(!mentionsPhone())
    }
}
