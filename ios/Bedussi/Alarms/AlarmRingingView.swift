import BedussiKit
import SwiftUI

/// Takes over the phone while this profile's alarm rings.
struct AlarmRingingView: View {
    let active: ActiveAlarm
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store

    var body: some View {
        VStack(spacing: 0) {
            Spacer()
            Caps(active.isNap ? "Nap over" : "Alarm")
            TimelineView(.everyMinute) { context in
                Text(context.date, format: .dateTime.hour().minute())
                    .font(.numeral(128))
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .foregroundStyle(Theme.ink)
            }
            .padding(.top, 8)
            Text(snapshot.profile(active.profileID)?.name ?? "")
                .font(.subheadline)
                .foregroundStyle(Theme.dim)
            Spacer()
            Spacer()
            VStack(spacing: 12) {
                Button {
                    store.send(.snoozeAlarm(id: active.id))
                } label: {
                    Text("Snooze 9 min")
                        .font(.headline)
                        .foregroundStyle(Theme.ink)
                        .frame(maxWidth: .infinity, minHeight: 60)
                }
                .buttonStyle(.plain)
                .glassEffect(.regular.interactive(), in: .rect(cornerRadius: 12))
                Button {
                    store.send(.stopAlarm(id: active.id))
                } label: {
                    Text("Stop")
                        .font(.headline)
                        .foregroundStyle(Theme.background)
                        .frame(maxWidth: .infinity, minHeight: 60)
                        .background(Theme.ink, in: .rect(cornerRadius: 12))
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 20)
        .padding(.bottom, 24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background {
            LinearGradient(colors: [Theme.warm.opacity(0), Theme.warm.opacity(0.3)], startPoint: UnitPoint(x: 0.5, y: 0.4), endPoint: .bottom)
                .background(Theme.background)
                .ignoresSafeArea()
        }
        .sensoryFeedback(.warning, trigger: active.startedAt)
    }
}
