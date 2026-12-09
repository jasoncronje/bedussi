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
            Caps("\(profile?.name ?? "") · \(active.isNap ? "nap" : "alarm")")
            Text(active.startedAt, format: .dateTime.hour().minute())
                .font(.system(size: 120, weight: .ultraLight))
                .monospacedDigit()
                .tracking(-4)
                .minimumScaleFactor(0.5)
                .lineLimit(1)
                .foregroundStyle(Theme.ink)
                .padding(.top, 12)
            Spacer()
            Spacer()
            VStack(spacing: 10) {
                Button("Snooze 9 min") {
                    store.send(.snoozeAlarm(id: active.id))
                }
                .buttonStyle(KeyButtonStyle())
                Button("Stop") {
                    store.send(.stopAlarm(id: active.id))
                }
                .buttonStyle(KeyButtonStyle(isFilled: true))
            }
            .font(.headline)
        }
        .padding(.horizontal, 16)
        .padding(.bottom, 24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background {
            LinearGradient(colors: [.clear, Theme.warm.opacity(0.35)], startPoint: .center, endPoint: .bottom)
                .background(Theme.background)
                .ignoresSafeArea()
        }
        .sensoryFeedback(.warning, trigger: active.startedAt)
    }
}
