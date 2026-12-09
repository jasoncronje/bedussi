import BedussiKit
import SwiftUI

/// Covers the app while an alarm rings.
struct AlarmRingingView: View {
    let active: ActiveAlarm
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store

    var body: some View {
        VStack(spacing: 12) {
            Spacer()
            Image(systemName: "alarm.waves.left.and.right.fill")
                .font(.largeTitle)
                .imageScale(.large)
                .symbolEffect(.bounce, options: .repeat(.continuous))
                .foregroundStyle(.tint)
                .accessibilityHidden(true)
            Text(active.startedAt, format: .dateTime.hour().minute())
                .font(.system(.largeTitle, design: .rounded, weight: .bold))
                .monospacedDigit()
            Text("Alarm · \(snapshot[profile: active.side].name)")
                .font(.title3)
                .foregroundStyle(.secondary)
            Spacer()

            Button {
                store.send(.snoozeAlarm(id: active.id))
            } label: {
                Text("Snooze")
                    .font(.title3.weight(.semibold))
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 8)
            }
            .buttonStyle(.glassProminent)

            Button {
                store.send(.stopAlarm(id: active.id))
            } label: {
                Text("Stop")
                    .font(.title3.weight(.semibold))
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 8)
            }
            .buttonStyle(.glass)
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(.ultraThinMaterial)
        .sensoryFeedback(.warning, trigger: active.startedAt)
        .accessibilityAddTraits(.isModal)
    }
}
