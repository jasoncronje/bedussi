import Foundation

extension HubSnapshot {
    /// The simulated hub's starting state.
    public static var demo: HubSnapshot {
        let night = DaySchedule(
            isEnabled: true,
            bedtime: TimeOfDay(hour: 22),
            bedtimeLevel: -10,
            wake: TimeOfDay(hour: 7),
            phases: [
                SchedulePhase(start: TimeOfDay(hour: 23, minute: 30), level: -35),
                SchedulePhase(start: TimeOfDay(hour: 5, minute: 30), level: 10),
            ]
        )
        var schedule = WeeklySchedule()
        for day in Weekday.allCases {
            schedule[day] = night
        }

        let presets = [
            BasePreset(name: "Sleep", head: 8, feet: 4),
            BasePreset(name: "Read", head: 45, feet: 10),
            BasePreset(name: "Relax", head: 25, feet: 20),
        ]
        let weekdays: Set<Weekday> = [.monday, .tuesday, .wednesday, .thursday, .friday]

        return HubSnapshot(
            hubName: "Demo bed",
            hubVersion: "simulated",
            soundscapes: [
                Soundscape(id: "white-noise", name: "White noise", symbol: "waveform"),
                Soundscape(id: "rain", name: "Rain", symbol: "cloud.rain"),
                Soundscape(id: "ocean", name: "Ocean", symbol: "water.waves"),
                Soundscape(id: "forest", name: "Forest", symbol: "tree"),
                Soundscape(id: "fan", name: "Fan", symbol: "fan"),
                Soundscape(id: "chimes", name: "Chimes", symbol: "bell"),
            ],
            leftProfile: Profile(
                name: "Left",
                schedule: schedule,
                alarms: [Alarm(time: TimeOfDay(hour: 6, minute: 30), weekdays: weekdays, soundID: "chimes")],
                presets: presets
            ),
            rightProfile: Profile(
                name: "Right",
                schedule: schedule,
                alarms: [Alarm(time: TimeOfDay(hour: 7, minute: 15), weekdays: weekdays, isEnabled: false)],
                presets: presets
            )
        )
    }
}
