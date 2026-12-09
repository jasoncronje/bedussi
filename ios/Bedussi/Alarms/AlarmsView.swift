import BedussiKit
import SwiftUI

/// Every alarm of one profile. The switch turns one off without losing it.
struct AlarmsView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var editing: Alarm?
    @Environment(BedStore.self) private var store

    var body: some View {
        Screen(title: "Alarms") {
            if profile.alarms.isEmpty {
                Text("No alarms")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 120)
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
                            VStack(alignment: .leading, spacing: 4) {
                                Text(alarm.time.text)
                                    .font(.numeral(44))
                                    .foregroundStyle(alarm.isEnabled ? Theme.ink : Theme.faint)
                                Text(detail(alarm))
                                    .font(.subheadline)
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
                        .tint(Theme.cool)
                    }
                    .padding(.vertical, 16)
                }
            }
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button("Add alarm", systemImage: "plus") {
                    editing = Alarm(soundID: snapshot.soundscapes.last?.id)
                }
            }
        }
        .sheet(item: $editing) { alarm in
            AlarmEditor(snapshot: snapshot, profile: profile, alarm: alarm)
        }
    }

    private func detail(_ alarm: Alarm) -> String {
        alarm.thermalWakeMinutes > 0 ? "\(alarm.daysText) · warms first" : alarm.daysText
    }
}
