import BedussiKit
import SwiftUI

/// Takes over the phone while this profile's alarm rings.
struct AlarmRingingView: View {
    let active: ActiveAlarm
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store

    var body: some View {
        let profile = snapshot.profile(active.profileID)
        VStack(spacing: 0) {
            Spacer()
            Image(systemName: active.isNap ? "zzz" : "alarm.waves.left.and.right.fill")
                .font(.system(size: 54))
                .foregroundStyle(Theme.alarm)
                .symbolEffect(.bounce, options: .repeat(.continuous))
                .padding(.bottom, 18)
            Caps(profile?.name ?? "")
            Text(active.startedAt, format: .dateTime.hour().minute())
                .font(.system(size: 120, weight: .thin, design: .rounded))
                .monospacedDigit()
                .tracking(-4)
                .minimumScaleFactor(0.5)
                .lineLimit(1)
                .foregroundStyle(Theme.ink)
                .padding(.top, 12)
            Spacer()
            Spacer()
            VStack(spacing: 10) {
                Button("Snooze 9 min", systemImage: "moon.zzz.fill") {
                    store.send(.snoozeAlarm(id: active.id))
                }
                .buttonStyle(KeyButtonStyle())
                Button("Stop", systemImage: "sun.max.fill") {
                    store.send(.stopAlarm(id: active.id))
                }
                .buttonStyle(KeyButtonStyle(isFilled: true, tint: Theme.alarm))
            }
            .font(.headline)
        }
        .padding(.horizontal, 16)
        .padding(.bottom, 24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background {
            LivingBackground(tint: Theme.warm)
        }
        .sensoryFeedback(.warning, trigger: active.startedAt)
    }
}
