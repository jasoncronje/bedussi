import BedussiKit
import SwiftUI

/// Move the Base now, and choose when it moves by itself.
struct ElevationView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @Environment(BedStore.self) private var store

    var body: some View {
        let base = snapshot.base
        Screen {
            ScreenHeader(title: "Elevation")
            BaseGlyph(head: base.head, feet: base.feet)
                .stroke(Theme.elevation, style: StrokeStyle(lineWidth: 5, lineCap: .round, lineJoin: .round))
                .frame(height: 90)
                .padding(.horizontal, 40)
                .padding(.vertical, 24)
                .animation(.linear(duration: 1), value: base.head)
                .animation(.linear(duration: 1), value: base.feet)
                .accessibilityHidden(true)
            PresetPicker(snapshot: snapshot) { preset in
                store.send(.moveBase(head: preset.head, feet: preset.feet))
            }
            .padding(.bottom, 16)

            angle("Head", base.targetHead, snapshot.baseLimits.maxHead) { store.send(.moveBase(head: $0, feet: base.targetFeet)) }
            angle("Feet", base.targetFeet, snapshot.baseLimits.maxFeet) { store.send(.moveBase(head: base.targetHead, feet: $0)) }
            if base.isMoving {
                Text("Moving…")
                    .font(.footnote)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }

            SectionLabel("By itself")
            Toggle(isOn: Binding(get: { profile.base.movesAtBedtime }, set: { isOn in
                store.save(profile) {
                    $0.base.movesAtBedtime = isOn
                    if $0.base.bedtimePresetID == nil {
                        $0.base.bedtimePresetID = snapshot.presets.first { $0.name == "Sleep" }?.id ?? snapshot.presets.first?.id
                    }
                }
            })) {
                Row(title: "At bedtime", subtitle: profile.base.movesAtBedtime ? profile.night.bedtime.text : nil, icon: "moon.fill", tint: Theme.nap)
            }
            .overlay(alignment: .top) { Hairline() }
            if profile.base.movesAtBedtime {
                Menu {
                    ForEach(snapshot.presets) { preset in
                        Button(preset.name) {
                            store.save(profile) { $0.base.bedtimePresetID = preset.id }
                        }
                    }
                } label: {
                    Row(title: "Moves to", icon: "arrow.up.right", tint: Theme.elevation) {
                        RowValue(snapshot.presets.first { $0.id == profile.base.bedtimePresetID }?.name ?? "Choose")
                    }
                }
                .buttonStyle(.plain)
            }
            Toggle(isOn: Binding(get: { profile.base.flatAfterAlarm }, set: { isOn in store.save(profile) { $0.base.flatAfterAlarm = isOn } })) {
                Row(title: "Flat after the alarm", icon: "alarm.fill", tint: Theme.alarm)
            }
            .overlay(alignment: .top) { Hairline() }

        }
        .toggleStyle(FlatToggleStyle(tint: Theme.elevation))
    }

    private func angle(_ name: String, _ value: Double, _ limit: Double, _ change: @escaping (Double) -> Void) -> some View {
        VStack(spacing: 0) {
            Hairline()
            HStack(spacing: 14) {
                Text(name)
                    .foregroundStyle(Theme.ink)
                    .frame(width: 46, alignment: .leading)
                    .accessibilityHidden(true)
                FlatSlider(label: name, value: value, range: 0...limit, tint: Theme.elevation, change: change)
                Text("\(Int(value))°")
                    .monospacedDigit()
                    .foregroundStyle(Theme.dim)
                    .frame(width: 36, alignment: .trailing)
            }
            .padding(.vertical, 6)
        }
    }
}
