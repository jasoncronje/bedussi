import BedussiKit
import SwiftUI

/// The three phases and when they start.
struct TemperatureView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @State private var isPickingBedtime = false
    @Environment(BedStore.self) private var store

    private var mood: Mood {
        .temperature(profile.target(at: .now)?.level ?? profile.night.nightLevel, limits: snapshot.limits)
    }

    var body: some View {
        Screen(title: "Temperature", mood: mood) {
            Panel {
            ForEach(NightPhase.allCases) { phase in
                let level = profile.night[phase]
                Row(title: phase.name, subtitle: starts(phase), showsLine: phase != .bedtime) {
                    HStack(spacing: 0) {
                        GlassKey(symbol: "minus", label: "\(phase.name) cooler", size: 44) {
                            step(phase, -1)
                        }
                        Text(unit.formatted(level: level))
                            .font(.numeral(28))
                            .foregroundStyle(level == 0 ? Theme.ink : Theme.temperature(level))
                            .contentTransition(.numericText(value: Double(level)))
                            .animation(.snappy(duration: 0.25), value: level)
                            .frame(width: 64)
                        GlassKey(symbol: "plus", label: "\(phase.name) warmer", size: 44) {
                            step(phase, 1)
                        }
                    }
                }
                .frame(minHeight: 72)
            }
            }
            .sensoryFeedback(.selection, trigger: profile.night)

            SectionLabel("Timing")
            Panel {
            Button {
                isPickingBedtime = true
            } label: {
                Row(title: "Bedtime", showsLine: false) {
                    RowValue(profile.night.bedtime.text)
                }
            }
            .buttonStyle(.plain)
            minutesRow("Start early", "before bedtime", [0, 15, 30, 45, 60], \.leadMinutes)
            Toggle(isOn: Binding(get: { profile.night.followSleep }, set: { on in store.save(profile) { $0.night.followSleep = on } })) {
                Row(title: "Follow sleep", subtitle: "Night starts at sleep", showsLine: false)
            }
            .tint(Theme.cool)
            .overlay(alignment: .top) {
                Hairline()
            }
            minutesRow(profile.night.followSleep ? "Night fallback" : "Night starts", "after bedtime", [30, 60, 90, 120], \.nightAfterMinutes)
            minutesRow("Dawn starts", profile.night.followSleep ? "after sleep" : "after Night", [120, 180, 240, 300, 360], \.dawnAfterMinutes)
            minutesRow("Turn off", "after the alarm", [0, 15, 30, 60], \.offAfterAlarmMinutes)
            }
        }
        .sheet(isPresented: $isPickingBedtime) {
            TimeSheet(title: "Bedtime", time: profile.night.bedtime) { time in
                store.save(profile) { $0.night.bedtime = time }
            }
        }
    }

    private func starts(_ phase: NightPhase) -> String {
        let night = profile.night
        switch phase {
        case .bedtime: return "From \(night.bedtime.text)"
        case .night where night.followSleep: return "When asleep"
        case .dawn where night.followSleep: return "\(Countdown.minutesText(night.dawnAfterMinutes)) after sleep"
        case .night: return "From \(TimeOfDay(minutes: night.bedtime.minutes + night.nightAfterMinutes).text)"
        case .dawn: return "From \(TimeOfDay(minutes: night.bedtime.minutes + night.nightAfterMinutes + night.dawnAfterMinutes).text)"
        }
    }

    private func step(_ phase: NightPhase, _ direction: Int) {
        store.save(profile) { $0.night[phase] = unit.stepped(level: $0.night[phase], by: direction, limits: snapshot.limits) }
    }

    private func minutesRow(_ title: String, _ suffix: String, _ options: [Int], _ path: WritableKeyPath<NightPlan, Int>) -> some View {
        Menu {
            Picker(title, selection: Binding(get: { profile.night[keyPath: path] }, set: { minutes in store.save(profile) { $0.night[keyPath: path] = minutes } })) {
                ForEach(options, id: \.self) { minutes in
                    Text(Countdown.minutesText(minutes)).tag(minutes)
                }
            }
        } label: {
            Row(title: title) {
                RowValue(profile.night[keyPath: path] == 0 ? "Off" : "\(Countdown.minutesText(profile.night[keyPath: path])) \(suffix)")
            }
        }
        .buttonStyle(.plain)
    }
}
