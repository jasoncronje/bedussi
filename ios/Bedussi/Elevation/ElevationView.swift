import BedussiKit
import SwiftUI

/// Move the Base now, and choose when it moves by itself.
struct ElevationView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @Environment(BedStore.self) private var store

    var body: some View {
        let base = snapshot.base
        Screen(title: "Elevation") {
            HStack(spacing: 0) {
                reading("Head", base.head)
                reading("Feet", base.feet)
            }
            .padding(.top, 24)
            Text(base.isMoving ? "Moving" : " ")
                .font(.subheadline)
                .foregroundStyle(Theme.dim)
                .padding(.top, 8)
                .padding(.bottom, 20)
                .accessibilityHidden(!base.isMoving)
            Panel {
            PresetPicker(snapshot: snapshot) { preset in
                store.send(.moveBase(head: preset.head, feet: preset.feet))
            }
            .padding(.vertical, 16)
            Hairline()
            angle("Head", base.targetHead, snapshot.baseLimits.maxHead) { store.send(.moveBase(head: $0, feet: base.targetFeet)) }
            angle("Feet", base.targetFeet, snapshot.baseLimits.maxFeet) { store.send(.moveBase(head: base.targetHead, feet: $0)) }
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
    }

    private func reading(_ name: String, _ value: Double) -> some View {
        VStack(spacing: 6) {
            Text("\(Int(value.rounded()))°")
                .font(.numeral(56))
                .foregroundStyle(Theme.ink)
                .contentTransition(.numericText(value: value))
                .animation(.snappy(duration: 0.25), value: Int(value.rounded()))
            Caps(name)
        }
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(name) \(Int(value.rounded())) degrees")
    }

    private func angle(_ name: String, _ value: Double, _ limit: Double, _ commit: @escaping (Double) -> Void) -> some View {
        HStack(spacing: 16) {
            Text(name)
                .foregroundStyle(Theme.ink)
                .frame(width: 48, alignment: .leading)
                .accessibilityHidden(true)
            CommitSlider(label: name, value: value, range: 0...limit, commit: commit)
            Text("\(Int(value))°")
                .monospacedDigit()
                .foregroundStyle(Theme.dim)
                .frame(width: 36, alignment: .trailing)
        }
        .frame(minHeight: 56)
    }
}
