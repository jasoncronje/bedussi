import BedussiKit
import SwiftUI

/// Things worth knowing before touching the dial: no water, priming, a snoozed alarm.
struct BedStatusBanners: View {
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store

    var body: some View {
        if !snapshot.hasWater {
            Label("The tank needs water.", systemImage: "drop.triangle.fill")
                .banner(tint: .red)
        }
        if snapshot.isPriming {
            Label("Priming the water lines…", systemImage: "drop.fill")
                .banner(tint: .blue)
        }
        ForEach(snapshot.activeAlarms) { active in
            if let until = active.snoozedUntil {
                HStack {
                    Label("Snoozed until \(until.formatted(date: .omitted, time: .shortened))", systemImage: "zzz")
                    Spacer()
                    Button("Stop") {
                        store.send(.stopAlarm(id: active.id))
                    }
                    .buttonStyle(.bordered)
                }
                .banner(tint: .orange)
            }
        }
    }
}

private extension View {
    func banner(tint: Color) -> some View {
        self
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding()
            .background(tint.opacity(0.15), in: .rect(cornerRadius: 20))
    }
}
