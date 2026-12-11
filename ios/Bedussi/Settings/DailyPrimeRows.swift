import BedussiKit
import SwiftUI

/// Priming once a day: a switch and, while it is on, the time with how the
/// last day went under it. Rows for the bed's panel in Settings.
struct DailyPrimeRows: View {
    let setting: DailyPrime

    @State private var isPickingTime = false
    @Environment(BedStore.self) private var store

    var body: some View {
        Toggle(isOn: Binding(get: { setting.enabled }, set: { store.send(.setDailyPrime(enabled: $0, time: setting.time)) })) {
            Row(title: "Prime every day", subtitle: subtitle, showsLine: false)
        }
        .tint(Theme.cool)
        .disabled(store.isOffline)
        .overlay(alignment: .top) {
            Hairline()
        }
        if setting.enabled {
            Button {
                isPickingTime = true
            } label: {
                Row(title: "Prime at") {
                    RowValue(setting.time.text)
                }
            }
            .disabled(store.isOffline)
            .sheet(isPresented: $isPickingTime) {
                TimeSheet(title: "Prime at", time: setting.time) { time in
                    store.send(.setDailyPrime(enabled: true, time: time))
                }
            }
            // Its own line, the panel wide: the hub's reason can be a sentence.
            if let last = setting.last {
                Text(last.text())
                    .font(.subheadline)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, -6)
                    .padding(.bottom, 14)
            }
        }
    }

    /// Short enough for one line beside the switch on the Duo's outer display.
    private var subtitle: String {
        store.isReadOnly ? "Eight Sleep primes for now" : "Once a day at a set time"
    }
}
