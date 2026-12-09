import BedussiKit
import SwiftUI

/// The alarm that rings next, with its switch. Opens the list of alarms.
struct NextAlarmRow: View {
    let profile: Profile
    let now: Date

    @Environment(BedStore.self) private var store

    var body: some View {
        let next = profile.nextAlarm(after: now)
        let shown = next?.alarm ?? profile.alarms.first
        VStack(spacing: 0) {
            HStack {
                NavigationLink(value: Route.alarms) {
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(spacing: 10) {
                            Image(systemName: next == nil ? "alarm" : "alarm.fill")
                                .font(.title2)
                                .foregroundStyle(next == nil ? Theme.faint : Theme.alarm)
                                .symbolEffect(.bounce, value: shown?.isEnabled)
                            Text(shown?.time.text ?? "No alarm")
                                .font(.largeTitle.weight(.regular))
                                .fontDesign(.rounded)
                                .monospacedDigit()
                                .foregroundStyle(next == nil ? Theme.faint : Theme.ink)
                        }
                        Text(subtitle(shown, next?.date))
                            .font(.footnote)
                            .foregroundStyle(Theme.dim)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                if let shown {
                    Toggle("Alarm at \(shown.time.text)", isOn: Binding(get: { shown.isEnabled }, set: { isOn in
                        store.save(profile) { profile in
                            if let index = profile.alarms.firstIndex(where: { $0.id == shown.id }) {
                                profile.alarms[index].isEnabled = isOn
                            }
                        }
                    }))
                    .labelsHidden()
                    .toggleStyle(FlatToggleStyle(tint: Theme.alarm))
                }
            }
            .padding(.vertical, 15)
        }
    }

    private func subtitle(_ alarm: Alarm?, _ date: Date?) -> String {
        guard let alarm else { return "Add an alarm" }
        guard let date else { return "\(alarm.daysText) · off" }
        return "\(alarm.daysText) · \(Countdown.text(to: date, from: now))"
    }
}
