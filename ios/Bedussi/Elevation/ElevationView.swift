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
    @State private var editing: BasePreset?

    /// Every preset but Flat, which is always 0° and 0°.
    private var editable: [BasePreset] {
        snapshot.presets.filter { $0.id != BasePreset.builtIn[0].id && $0.name != BasePreset.builtIn[0].name }
    }

    var body: some View {
        let base = snapshot.base
        Screen(title: "Elevation") {
            if snapshot.baseIsOffline {
                OfflineNote(text: "The Base is offline. Check that it has power.")
            }
            Panel {
            PresetPicker(snapshot: snapshot) { preset in
                pendingHead = nil
                pendingFeet = nil
                store.send(.moveBase(head: preset.head, feet: preset.feet))
            }
            .padding(.vertical, 16)
            AngleRow(name: "Head", target: shownHead, current: base.head, limit: snapshot.baseLimits.maxHead) { pendingHead = $0 }
            AngleRow(name: "Feet", target: shownFeet, current: base.feet, limit: snapshot.baseLimits.maxFeet) { pendingFeet = $0 }
            }
            .disabled(snapshot.baseIsOffline)
            .opacity(snapshot.baseIsOffline ? 0.4 : 1)

            SectionLabel("Presets")
            Panel {
            ForEach(editable) { preset in
                Button {
                    editing = preset
                } label: {
                    Row(title: preset.name, icon: preset.icon, showsLine: preset.id != editable.first?.id) {
                        RowValue("\(Int(preset.head.rounded()))° · \(Int(preset.feet.rounded()))°")
                    }
                }
                .buttonStyle(.plain)
                .accessibilityLabel("\(preset.name), head \(Int(preset.head.rounded())) degrees, feet \(Int(preset.feet.rounded())) degrees")
            }
            }

            if store.movesBaseBySchedule {
                SectionLabel("Automatic")
                Panel {
                SwitchRow(isOn: Binding(get: { profile.base.movesAtBedtime }, set: { isOn in
                    store.save(profile) {
                        $0.base.movesAtBedtime = isOn
                        if $0.base.bedtimePresetID == nil {
                            $0.base.bedtimePresetID = snapshot.presets.first { $0.name == "Sleep" }?.id ?? snapshot.presets.first?.id
                        }
                    }
                }), title: "Move at bedtime", showsLine: false)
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
                SwitchRow(isOn: Binding(get: { profile.base.flatAfterAlarm }, set: { isOn in store.save(profile) { $0.base.flatAfterAlarm = isOn } }), title: "Flat after the alarm")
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
        .sheet(item: $editing) { preset in
            PresetEditor(preset: preset, base: snapshot.base, limits: snapshot.baseLimits) { saved in
                store.send(.savePreset(saved))
            }
        }
    }
}
