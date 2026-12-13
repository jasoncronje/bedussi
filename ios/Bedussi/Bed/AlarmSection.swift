import BedussiKit
import SwiftUI

/// The alarm that rings next, with its switch; or the snoozed one, with Stop.
struct AlarmSection: View {
    let snapshot: HubSnapshot
    let profile: Profile
    let now: Date

    @Environment(BedStore.self) private var store

    var body: some View {
        let next = profile.nextAlarm(after: now, calendar: snapshot.alarmCalendar)
        let shown = next?.alarm ?? profile.alarms.first
        let snoozed = snapshot.activeAlarms.first { $0.profileID == profile.id && !$0.isRinging }
        Panel {
            SectionHeader(title: "Alarm", route: .alarms)
            if let snoozed, let until = snoozed.snoozedUntil {
                HStack {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(until, format: .dateTime.hour().minute())
                            .font(.numeral(44))
                            .foregroundStyle(Theme.warm)
                        Text("Snoozed · rings again \(Countdown.text(to: until, from: now))")
                            .font(.subheadline)
                            .foregroundStyle(Theme.dim)
                    }
                    Spacer()
                    Button("Stop") {
                        store.send(.stopAlarm(id: snoozed.id))
                    }
                    .buttonStyle(.glass)
                }
                .padding(.bottom, 12)
            } else {
                HStack {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(shown?.time.text ?? "None")
                            .font(.numeral(44))
                            .foregroundStyle(next == nil ? Theme.faint : Theme.ink)
                        Text(subtitle(shown, next?.date))
                            .font(.subheadline)
                            .foregroundStyle(Theme.dim)
                    }
                    Spacer()
                    if let shown {
                        Toggle("Alarm at \(shown.time.text)", isOn: Binding(get: { shown.isEnabled }, set: { isOn in
                            store.save(profile) { profile in
                                if let index = profile.alarms.firstIndex(where: { $0.id == shown.id }) {
                                    profile.alarms[index].isEnabled = isOn
                                }
                            }
                        }))
                        .labelsHidden()
                        .tint(Theme.cool)
                    }
                }
                .padding(.bottom, 12)
                if let warning = shown?.bedOutputWarning(in: snapshot, for: profile, isDemo: store.isDemo) {
                    Text(warning)
                        .font(.subheadline)
                        .foregroundStyle(Theme.warm)
                        .padding(.bottom, 12)
                }
            }
        }
    }

    private func subtitle(_ alarm: Alarm?, _ date: Date?) -> String {
        guard let alarm else { return "Add one" }
        guard let date else { return "\(alarm.daysText) · off" }
        if date.timeIntervalSince(now) < 24 * 60 * 60 {
            return "\(alarm.daysText) · \(Countdown.text(to: date, from: now))"
        }
        var format = Date.FormatStyle.dateTime.weekday(.wide)
        format.timeZone = snapshot.alarmCalendar.timeZone
        return "Next \(date.formatted(format)) · \(alarm.daysText)"
    }
}
