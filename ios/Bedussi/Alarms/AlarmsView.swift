import BedussiKit
import SwiftUI

/// Every alarm of one profile. The switch turns one off without losing it.
struct AlarmsView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var editing: Alarm?
    @Environment(BedStore.self) private var store

    var body: some View {
        Screen(title: "Alarms", mood: .warm) {
            if profile.alarms.isEmpty {
                Text("No alarms")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 120)
            }
            ForEach(profile.alarms) { alarm in
                ScheduleCard(time: alarm.time, detail: detail(alarm), isEnabled: alarm.isEnabled,
                             hint: "Edits this alarm", edit: { editing = alarm }) {
                    Toggle("Alarm at \(alarm.time.text)", isOn: Binding(get: { alarm.isEnabled }, set: { isOn in
                        store.save(profile) { profile in
                            if let index = profile.alarms.firstIndex(where: { $0.id == alarm.id }) {
                                profile.alarms[index].isEnabled = isOn
                            }
                        }
                    }))
                }
            }
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button("Add alarm", systemImage: "plus") {
                    editing = Alarm(soundID: snapshot.alarmSounds.first?.id)
                }
            }
        }
        .sheet(item: $editing) { alarm in
            AlarmEditor(snapshot: snapshot, profile: profile, alarm: alarm)
        }
    }

    private func detail(_ alarm: Alarm) -> String {
        if let warning = alarm.bedOutputWarning(in: snapshot, for: profile, isDemo: store.isDemo) {
            return alarm.daysText + "\n" + warning
        }
        return alarm.thermalWakeMinutes > 0 ? "\(alarm.daysText) · warms first" : alarm.daysText
    }
}
