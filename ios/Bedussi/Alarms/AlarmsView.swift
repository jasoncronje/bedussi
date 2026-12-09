import BedussiKit
import SwiftUI

/// Every alarm of one profile. The switch turns one off without losing it.
struct AlarmsView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var editing: Alarm?
    @Environment(BedStore.self) private var store

    var body: some View {
        Screen {
            ScreenHeader(title: "Alarms", trailing: "Add alarm", trailingSymbol: "plus") {
                editing = Alarm(soundID: snapshot.soundscapes.last?.id)
            }
            if profile.alarms.isEmpty {
                ContentUnavailableView("No alarms", systemImage: "alarm")
                    .padding(.top, 60)
            }
            ForEach(profile.alarms) { alarm in
                VStack(spacing: 0) {
                    if alarm.id != profile.alarms.first?.id {
                        Hairline()
                    }
                    HStack {
                        Button {
                            editing = alarm
                        } label: {
                            VStack(alignment: .leading, spacing: 6) {
                                Text(alarm.time.text)
                                    .font(.largeTitle)
                                    .fontDesign(.rounded)
                                    .monospacedDigit()
                                    .foregroundStyle(alarm.isEnabled ? Theme.ink : Theme.faint)
                                HStack(spacing: 10) {
                                    Text(alarm.daysText)
                                    if alarm.thermalWakeMinutes > 0 {
                                        Image(systemName: "flame.fill")
                                            .foregroundStyle(alarm.isEnabled ? Theme.warm : Theme.faint)
                                    }
                                    if alarm.vibrates {
                                        Image(systemName: "iphone.radiowaves.left.and.right")
                                    }
                                    if alarm.soundID != nil {
                                        Image(systemName: "speaker.wave.2.fill")
                                    }
                                }
                                .font(.footnote)
                                .foregroundStyle(Theme.dim)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .accessibilityHint("Edits this alarm")
                        Toggle("Alarm at \(alarm.time.text)", isOn: Binding(get: { alarm.isEnabled }, set: { isOn in
                            store.save(profile) { profile in
                                if let index = profile.alarms.firstIndex(where: { $0.id == alarm.id }) {
                                    profile.alarms[index].isEnabled = isOn
                                }
                            }
                        }))
                        .labelsHidden()
                        .toggleStyle(FlatToggleStyle(tint: Theme.alarm))
                    }
                    .padding(.vertical, 15)
                }
            }
        }
        .sheet(item: $editing) { alarm in
            AlarmEditor(snapshot: snapshot, profile: profile, alarm: alarm)
        }
    }
}
