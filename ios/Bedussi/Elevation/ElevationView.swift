import BedussiKit
import SwiftUI

/// Move the Base now, and choose when it moves by itself.
struct ElevationView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @Environment(BedStore.self) private var store
    /// Angles just tapped and not yet confirmed by the hub.
    @State private var pendingHead: Double?
    @State private var pendingFeet: Double?

    private var shownHead: Double { pendingHead ?? snapshot.base.targetHead }
    private var shownFeet: Double { pendingFeet ?? snapshot.base.targetFeet }
    private var pending: [Double?] { [pendingHead, pendingFeet] }

    var body: some View {
        let base = snapshot.base
        Screen(title: "Elevation") {
            Panel {
            PresetPicker(snapshot: snapshot) { preset in
                pendingHead = nil
                pendingFeet = nil
                store.send(.moveBase(head: preset.head, feet: preset.feet))
            }
            .padding(.vertical, 16)
            angle("Head", shownHead, at: base.head, limit: snapshot.baseLimits.maxHead) { pendingHead = $0 }
            angle("Feet", shownFeet, at: base.feet, limit: snapshot.baseLimits.maxFeet) { pendingFeet = $0 }
            }

            if store.movesBaseBySchedule {
                SectionLabel("Automatic")
                Panel {
                Toggle(isOn: Binding(get: { profile.base.movesAtBedtime }, set: { isOn in
                    store.save(profile) {
                        $0.base.movesAtBedtime = isOn
                        if $0.base.bedtimePresetID == nil {
                            $0.base.bedtimePresetID = snapshot.presets.first { $0.name == "Sleep" }?.id ?? snapshot.presets.first?.id
                        }
                    }
                })) {
                    Row(title: "Move at bedtime", showsLine: false)
                }
                .tint(Theme.cool)
                if profile.base.movesAtBedtime {
                    Menu {
                        Picker("Moves to", selection: Binding(get: { profile.base.bedtimePresetID }, set: { id in store.save(profile) { $0.base.bedtimePresetID = id } })) {
                            ForEach(snapshot.presets) { preset in
                                Text(preset.name).tag(Optional(preset.id))
                            }
                        }
                    } label: {
                        Row(title: "Moves to") {
                            RowValue(snapshot.presets.first { $0.id == profile.base.bedtimePresetID }?.name ?? "Choose")
                        }
                    }
                    .buttonStyle(.plain)
                }
                Toggle(isOn: Binding(get: { profile.base.flatAfterAlarm }, set: { isOn in store.save(profile) { $0.base.flatAfterAlarm = isOn } })) {
                    Row(title: "Flat after the alarm")
                }
                .tint(Theme.cool)
                }
            }
        }
        // Taps gather for a moment, then go to the hub as one move.
        .task(id: pending) {
            guard pendingHead != nil || pendingFeet != nil else { return }
            try? await Task.sleep(for: .milliseconds(400))
            guard !Task.isCancelled else { return }
            store.send(.moveBase(head: shownHead, feet: shownFeet))
            try? await Task.sleep(for: .seconds(5))
            guard !Task.isCancelled else { return }
            pendingHead = nil
            pendingFeet = nil
        }
        .onChange(of: snapshot.base.targetHead) {
            if snapshot.base.targetHead == pendingHead { pendingHead = nil }
        }
        .onChange(of: snapshot.base.targetFeet) {
            if snapshot.base.targetFeet == pendingFeet { pendingFeet = nil }
        }
        .sensoryFeedback(.selection, trigger: pending)
    }

    /// One angle with a key either side: a degree a tap, stopping at the limits.
    private func angle(_ name: String, _ target: Double, at current: Double, limit: Double, set: @escaping (Double) -> Void) -> some View {
        let isMoving = Int(current.rounded()) != Int(target.rounded())
        return Row(title: name, subtitle: isMoving ? "At \(Int(current.rounded()))°" : nil) {
            HStack(spacing: 0) {
                GlassKey(symbol: "minus", label: "\(name) lower", size: 44) {
                    set(max(0, target.rounded() - 1))
                }
                .disabled(target <= 0)
                Text("\(Int(target.rounded()))°")
                    .font(.numeral(28))
                    .foregroundStyle(Theme.ink)
                    .contentTransition(.numericText(value: target))
                    .animation(.snappy(duration: 0.25), value: Int(target.rounded()))
                    .frame(width: 64)
                    .accessibilityLabel("\(name) \(Int(target.rounded())) degrees")
                GlassKey(symbol: "plus", label: "\(name) higher", size: 44) {
                    set(min(limit, target.rounded() + 1))
                }
                .disabled(target >= limit)
            }
        }
        .frame(minHeight: 72)
    }
}
