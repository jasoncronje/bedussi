import Foundation

extension HubSnapshot {
    /// The simulated hub's starting state.
    public static var demo: HubSnapshot {
        let sleep = BasePreset(name: "Sleep", head: 8, feet: 4)
        let presets = [
            BasePreset(name: "Flat", head: 0, feet: 0),
            sleep,
            BasePreset(name: "Relax", head: 25, feet: 20),
            BasePreset(name: "Read", head: 45, feet: 10),
        ]
        let weekdays: Set<Weekday> = [.monday, .tuesday, .wednesday, .thursday, .friday]

        return HubSnapshot(
            hubName: "Demo bed",
            hubVersion: "simulated",
            presets: presets,
            soundscapes: [
                Soundscape(id: "brown-noise", name: "Brown noise", symbol: "waveform"),
                Soundscape(id: "white-noise", name: "White noise", symbol: "waveform"),
                Soundscape(id: "rain", name: "Rain", symbol: "cloud.rain"),
                Soundscape(id: "ocean", name: "Ocean", symbol: "water.waves"),
                Soundscape(id: "chimes", name: "Chimes", symbol: "bell"),
            ],
            profiles: [
                Profile(
                    name: "Me",
                    zone: .left,
                    night: NightPlan(bedtime: TimeOfDay(hour: 21, minute: 20), bedtimeLevel: 0, nightLevel: -50, dawnLevel: 0),
                    alarms: [
                        Alarm(time: TimeOfDay(hour: 6, minute: 30), weekdays: weekdays, thermalWakeMinutes: 30, thermalWakeLevel: 40, soundID: "chimes"),
                        Alarm(time: TimeOfDay(hour: 8, minute: 30), weekdays: [.saturday, .sunday], isEnabled: false),
                    ],
                    base: BaseAutomation(movesAtBedtime: true, bedtimePresetID: sleep.id, flatAfterAlarm: true),
                    audio: AudioAutomation(playsAtBedtime: true, soundID: "brown-noise", minutes: 30)
                ),
                Profile(
                    name: "Partner",
                    zone: .right,
                    night: NightPlan(bedtime: TimeOfDay(hour: 22, minute: 30), bedtimeLevel: 10, nightLevel: -10, dawnLevel: 10),
                    alarms: [Alarm(time: TimeOfDay(hour: 7, minute: 15), weekdays: weekdays, isEnabled: false)]
                ),
            ]
        )
    }
}
