import BedussiKit
import SwiftUI

struct AlarmRow: View {
    let alarm: Alarm
    let side: Side
    let onEdit: () -> Void

    @Environment(BedStore.self) private var store
    @State private var isEnabled = false

    var body: some View {
        HStack {
            Button(action: onEdit) {
                VStack(alignment: .leading) {
                    Text(alarm.time.formatted)
                        .font(.system(.title, design: .rounded, weight: .medium))
                        .monospacedDigit()
                    Text(alarm.summary)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .foregroundStyle(alarm.isEnabled ? .primary : .secondary)

            Toggle("On", isOn: $isEnabled)
                .labelsHidden()
        }
        .onChange(of: alarm.isEnabled, initial: true) {
            isEnabled = alarm.isEnabled
        }
        .onChange(of: isEnabled) {
            guard isEnabled != alarm.isEnabled else { return }
            var changed = alarm
            changed.isEnabled = isEnabled
            store.send(.saveAlarm(side, changed))
        }
    }
}
