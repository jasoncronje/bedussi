import BedussiKit
import SwiftUI

/// The three phases and when they start.
struct TemperatureView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @State private var isPickingBedtime = false
    @Environment(BedStore.self) private var store

    var body: some View {
        Screen {
            ScreenHeader(title: "Temperature")
            ForEach(NightPhase.allCases) { phase in
                Row(title: phase.name, subtitle: starts(phase), icon: phase.symbol, tint: tint(phase), showsLine: phase != .bedtime) {
                    HStack(spacing: 0) {
                        Button {
                            step(phase, -1)
                        } label: {
                            Image(systemName: "snowflake")
                        }
                        .buttonStyle(KeyButtonStyle(height: 44, tint: Theme.cool))
                        .accessibilityLabel("\(phase.name) cooler")
                        Text(unit.formatted(level: profile.night[phase]))
                            .font(.title2.weight(.light))
                            .monospacedDigit()
                            .fontDesign(.rounded)
                            .foregroundStyle(tint(phase))
                            .contentTransition(.numericText(value: Double(profile.night[phase])))
                            .animation(.snappy, value: profile.night[phase])
                            .frame(width: 64)
                        Button {
                            step(phase, 1)
                        } label: {
                            Image(systemName: "flame.fill")
                        }
                        .buttonStyle(KeyButtonStyle(height: 44, tint: Theme.warm))
                        .accessibilityLabel("\(phase.name) warmer")
                    }
                    .frame(width: 152)
                }
            }

            SectionLabel("Timing")
            Button {
                isPickingBedtime = true
            } label: {
                Row(title: "Bedtime", icon: "moon.fill", tint: Theme.nap) {
                    RowValue(profile.night.bedtime.text)
                }
            }
            .buttonStyle(.plain)
            minutesRow("Start early", "hourglass", [0, 15, 30, 45, 60], \.leadMinutes)
            minutesRow("Night after", "moon.stars.fill", [30, 60, 90, 120], \.nightAfterMinutes)
            minutesRow("Dawn after", "sunrise.fill", [120, 180, 240, 300, 360], \.dawnAfterMinutes)
            minutesRow("Off after alarm", "power", [0, 15, 30, 60], \.offAfterAlarmMinutes)
        }
        .sheet(isPresented: $isPickingBedtime) {
            TimeSheet(title: "Bedtime", time: profile.night.bedtime) { time in
                store.save(profile) { $0.night.bedtime = time }
            }
        }
    }

    private func tint(_ phase: NightPhase) -> Color {
        let level = profile.night[phase]
        return level > 0 ? Theme.warm : level < 0 ? Theme.cool : Theme.ink
    }

    private func starts(_ phase: NightPhase) -> String {
        let night = profile.night
        switch phase {
        case .bedtime: return "From \(night.bedtime.text)"
        case .night: return "From \(TimeOfDay(minutes: night.bedtime.minutes + night.nightAfterMinutes).text)"
        case .dawn: return "From \(TimeOfDay(minutes: night.bedtime.minutes + night.nightAfterMinutes + night.dawnAfterMinutes).text)"
        }
    }

    private func step(_ phase: NightPhase, _ direction: Int) {
        store.save(profile) { $0.night[phase] = unit.stepped(level: $0.night[phase], by: direction, limits: snapshot.limits) }
    }

    private func minutesRow(_ title: String, _ icon: String, _ options: [Int], _ path: WritableKeyPath<NightPlan, Int>) -> some View {
        Menu {
            ForEach(options, id: \.self) { minutes in
                Button(Countdown.minutesText(minutes)) {
                    store.save(profile) { $0.night[keyPath: path] = minutes }
                }
            }
        } label: {
            Row(title: title, icon: icon) {
                RowValue(Countdown.minutesText(profile.night[keyPath: path]))
            }
        }
        .buttonStyle(.plain)
    }
}
