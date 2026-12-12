import Foundation

extension HubSnapshot {
    /// The simulated hub's starting state.
    public static var demo: HubSnapshot {
        let presets = BasePreset.builtIn
        let sleep = presets[1]
        let weekdays: Set<Weekday> = [.monday, .tuesday, .wednesday, .thursday, .friday]

        var demo = HubSnapshot(
            hubName: "Demo bed",
            hubVersion: "simulated",
            presets: presets,
            speaker: SpeakerState(endel: false),
            soundscapes: [
                Soundscape(id: "brown-noise", name: "Brown noise", symbol: "waveform"),
                Soundscape(id: "white-noise", name: "White noise", symbol: "waveform"),
                Soundscape(id: "rain", name: "Rain", symbol: "cloud.rain"),
                Soundscape(id: "ocean", name: "Ocean", symbol: "water.waves"),
                Soundscape(id: "chimes", name: "Chimes", symbol: "bell"),
            ],
            alarmTones: [
                Soundscape(id: "awaken", name: "Awaken", symbol: "sunrise"),
                Soundscape(id: "rise", name: "Rise", symbol: "arrow.up.right"),
                Soundscape(id: "bounce", name: "Bounce", symbol: "circle.dotted"),
                Soundscape(id: "gallop", name: "Gallop", symbol: "hare"),
                Soundscape(id: "sway", name: "Sway", symbol: "wind"),
                Soundscape(id: "platinum", name: "Platinum", symbol: "sparkles"),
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
                    base: BaseAutomation(flatAfterAlarm: true),
                    audio: AudioAutomation(soundID: "brown-noise", minutes: 30),
                    routines: [BedtimeRoutine(weekdays: Set(Weekday.allCases), bedtime: TimeOfDay(hour: 21, minute: 20),
                                              basePresetID: sleep.id, audio: .init(soundID: "brown-noise"))]
                ),
                Profile(
                    name: "Partner",
                    zone: .right,
                    night: NightPlan(bedtime: TimeOfDay(hour: 22, minute: 30), bedtimeLevel: 10, nightLevel: -10, dawnLevel: 10),
                    alarms: [Alarm(time: TimeOfDay(hour: 7, minute: 15), weekdays: weekdays, isEnabled: false)]
                ),
            ]
        )
        demo.taps = TapSettings()
        // Made up: on, and the last day skipped because a side was on.
        let time = TimeOfDay(hour: 14)
        let today = time.date(on: .now)
        let lastDue = today <= .now ? today : time.date(on: today.addingTimeInterval(-86_400))
        demo.dailyPrime = DailyPrime(
            enabled: true,
            time: time,
            last: DailyPrime.Result(at: lastDue, outcome: .skipped, reason: "the left side is on")
        )
        demo.nightStart = NightStart(mode: .on)
        let found = Date(timeIntervalSinceNow: -40 * 86_400)
        demo.accessories = Accessories(
            base: Accessory(status: .connected, firstSeen: found),
            speaker: Accessory(status: .connected, firstSeen: found)
        )
        return demo
    }
}
