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
                Row(title: phase.name, subtitle: starts(phase), showsLine: phase != .bedtime) {
                    HStack(spacing: 0) {
                        Button {
                            step(phase, -1)
                        } label: {
                            Image(systemName: "minus")
                        }
                        .accessibilityLabel("\(phase.name) cooler")
                        Text(unit.formatted(level: profile.night[phase]))
                            .font(.title2.weight(.light))
                            .monospacedDigit()
                            .foregroundStyle(Theme.ink)
                            .frame(width: 64)
                        Button {
                            step(phase, 1)
                        } label: {
                            Image(systemName: "plus")
                        }
                        .accessibilityLabel("\(phase.name) warmer")
                    }
                    .buttonStyle(KeyButtonStyle(height: 44))
                    .frame(width: 152)
                }
            }
            .padding(.top, phaseTopPadding)

            SectionLabel("Timing")
            Button {
                isPickingBedtime = true
            } label: {
                Row(title: "Bedtime") {
                    RowValue(profile.night.bedtime.text)
                }
            }
            .buttonStyle(.plain)
            minutesRow("Start early", "So the bed is ready at bedtime", [0, 15, 30, 45, 60], \.leadMinutes)
            minutesRow("Night starts", "After bedtime", [30, 60, 90, 120], \.nightAfterMinutes)
            minutesRow("Dawn starts", "After Night", [120, 180, 240, 300, 360], \.dawnAfterMinutes)
            minutesRow("Turn off", "After the morning's alarm", [0, 15, 30, 60], \.offAfterAlarmMinutes)
        }
        .sheet(isPresented: $isPickingBedtime) {
            TimeSheet(title: "Bedtime", time: profile.night.bedtime) { time in
                store.save(profile) { $0.night.bedtime = time }
            }
        }
    }

    private var phaseTopPadding: CGFloat { 0 }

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

    private func minutesRow(_ title: String, _ subtitle: String, _ options: [Int], _ path: WritableKeyPath<NightPlan, Int>) -> some View {
        Menu {
            ForEach(options, id: \.self) { minutes in
                Button(Countdown.minutesText(minutes)) {
                    store.save(profile) { $0.night[keyPath: path] = minutes }
                }
            }
        } label: {
            Row(title: title, subtitle: subtitle) {
                RowValue(Countdown.minutesText(profile.night[keyPath: path]))
            }
        }
        .buttonStyle(.plain)
    }
}
